# Verifica dei-app.exe en release (T3.8): sin consola, /api/estado, acceso directo y DLL de cada .exe.
# Uso: .\scripts\verificar-app.ps1 [-Release <carpeta con dei.exe y dei-app.exe>]
param(
    [string]$Release = 'D:\dev\cargo-target-par\release',
    [int]$Puerto = 8199
)
$ErrorActionPreference = 'Stop'
$dumpbin = (Get-ChildItem 'C:\Program Files\Microsoft Visual Studio\*\*\VC\Tools\MSVC\*\bin\HostX64\x64\dumpbin.exe' | Select-Object -Last 1).FullName

foreach ($e in 'dei.exe', 'dei-app.exe') {
    $dll = & $dumpbin /dependents (Join-Path $Release $e) | Where-Object { $_ -match '^\s+\S+\.dll\s*$' } | ForEach-Object { $_.Trim() }
    Write-Output "DLL $e : $($dll -join ', ')"
}
$sub = & $dumpbin /headers (Join-Path $Release 'dei-app.exe') | Select-String '\(Windows'
Write-Output "subsistema dei-app.exe: $($sub | Select-Object -First 1)"

# Sin consola: el proceso no tiene conhost hijo ni ventana propia, y /api/estado responde.
$carpeta = Join-Path $env:TEMP ('dei-app-prueba-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory $carpeta | Out-Null
$p = Start-Process (Join-Path $Release 'dei-app.exe') -ArgumentList '--sin-navegador', '--puerto', $Puerto, '--carpeta', $carpeta -PassThru
try {
    $r = $null
    for ($i = 0; $i -lt 30 -and -not $r; $i++) {
        Start-Sleep -Milliseconds 300
        try { $r = Invoke-RestMethod "http://127.0.0.1:$Puerto/api/estado" } catch {}
    }
    if (-not $r) { throw 'no responde /api/estado' }
    Write-Output "/api/estado: rol=$($r.rol) tope_gb=$($r.tope_gb) ofrecer_acceso=$($r.ofrecer_acceso)"
    $p.Refresh()
    Write-Output "MainWindowHandle=$($p.MainWindowHandle) (0 = sin ventana)"
    $hijos = Get-CimInstance Win32_Process -Filter "ParentProcessId=$($p.Id)" | Select-Object -ExpandProperty Name
    Write-Output "hijos de dei-app: [$($hijos -join ', ')] (sin conhost.exe = sin consola)"
    # Una sola instancia: la segunda sale sola y deja constancia en el log.
    $q = Start-Process (Join-Path $Release 'dei-app.exe') -ArgumentList '--sin-navegador', '--puerto', $Puerto, '--carpeta', $carpeta -PassThru
    $q.WaitForExit(10000) | Out-Null
    Write-Output "segunda instancia: salio=$($q.HasExited) codigo=$($q.ExitCode)"
    Write-Output "log:"; Get-Content (Join-Path $carpeta 'dei-app.log')
} finally {
    Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue
}

# Acceso directo en carpeta temporal: --crear-acceso usa Escritorio/Inicio reales, asi que aca se prueba la funcion via test
# (app::tests::crea_acceso_en_carpeta_temporal); en el equipo real se crea y se borra el de prueba.
Remove-Item -Recurse -Force $carpeta
