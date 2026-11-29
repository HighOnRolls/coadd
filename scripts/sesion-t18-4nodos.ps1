# T1.8 parte 4: Qwen3-30B-A3B Q4_K_M en 4 bloques por el cable (costo por salto).
#   principal: coordinador con capas 0..=11 (sin cabeza) + un `dei nodo` local con 12..=23 (loopback);
#   MELINA: dos `dei nodo` con 24..=35 y 36..=47 (puertos 47002 y 47003, con --mmap).
# Mide un calentamiento + 3 repeticiones de 129 tokens (prompt 'The') y una corrida de 32 tokens con prompt fijo.
# Lanzar con Start-Process. Crudos en <Salida>. Durante la medicion no corre nada mas.
param(
    [string]$Salida = 'D:\dev\dei\docs\reportes\T1.8-crudos\q4-4nodos',
    [string]$Dei = 'D:\dev\cargo-target\release\dei.exe',
    [string]$Modelo = 'D:\dev\modelos\Qwen3-30B-A3B-Q4_K_M.gguf',
    [string]$Bloques = 'D:\dev\modelos\bloques',
    [int]$Repeticiones = 3,
    [int]$Hilos = 4
)
$ErrorActionPreference = 'Stop'
$Utf8 = New-Object Text.UTF8Encoding($false)
$Nodo = 'D:\dev\dei\scripts\nodo-remoto-t18.ps1'
$Claves = Join-Path $env:TEMP 'dei-t18'
New-Item -ItemType Directory -Force $Claves | Out-Null
function Registrar($t) { Add-Content (Join-Path $Salida 'sesion.log') ("{0} {1}" -f (Get-Date -Format 's'), $t) }
function Ram { Add-Type -AssemblyName Microsoft.VisualBasic; '{0:N2} GB' -f ((New-Object Microsoft.VisualBasic.Devices.ComputerInfo).AvailablePhysicalMemory / 1GB) }
$sha = @{}
foreach ($l in (Get-Content (Join-Path $Salida 'sha256-local.txt'))) { $p = $l.Trim() -split ' '; $sha[$p[0]] = $p[1] }
$local = $null
try {
    Registrar "RAM libre principal: $(Ram)"
    & $Nodo -Accion matar | Out-Null
    # nodo local (capas 12..=23)
    $errLocal = Join-Path $Salida 'nodo-local.err'
    $local = Start-Process -FilePath $Dei -ArgumentList @('nodo', '--escuchar', '/ip4/127.0.0.1/tcp/47011', '--clave', (Join-Path $Claves 'nodo-local.key'), '--hilos', $Hilos, '--mmap') `
        -RedirectStandardOutput (Join-Path $Salida 'nodo-local.out') -RedirectStandardError $errLocal -PassThru -WindowStyle Hidden
    $idLocal = $null
    for ($i = 0; $i -lt 30 -and -not $idLocal; $i++) {
        Start-Sleep -Seconds 1
        if ((Test-Path $errLocal) -and ((Get-Content $errLocal -Raw) -match '/ip4/127\.0\.0\.1/tcp/47011/p2p/(\S{40,})')) { $idLocal = $Matches[1] }
    }
    if (-not $idLocal) { throw 'el nodo local no dijo donde escucha' }
    # En el mismo proceso (no `powershell -File`): un proceso hijo daria su stdout al ssh que queda vivo y la tuberia no cerraria nunca.
    & $Nodo -Nombre nodoB -Puerto 47002 -Hilos $Hilos -Salida $Salida | Out-Null
    & $Nodo -Nombre nodoC -Puerto 47003 -Hilos $Hilos -Salida $Salida | Out-Null
    $dirB = (Get-Content (Join-Path $Salida 'nodoB.dir') -Raw).Trim()
    $dirC = (Get-Content (Join-Path $Salida 'nodoC.dir') -Raw).Trim()
    $m = $Modelo.Replace('\', '/'); $b = $Bloques.Replace('\', '/')
    $plan = Join-Path $Salida 'plan.toml'
    $txt = "modelo = '$m'`n[primer_bloque]`nruta = '$b/q4n-0-11-sc.gguf'`nhasta = 11`n"
    $txt += "[[nodos]]`nmultiaddr = '/ip4/127.0.0.1/tcp/47011/p2p/$idLocal'`nruta = '$b/q4n-12-23-sc.gguf'`ndesde = 12`nhasta = 23`nsha256 = '$($sha['q4n-12-23-sc.gguf'])'`n"
    $txt += "[[nodos]]`nmultiaddr = '$dirB'`nruta = 'C:/Users/dei/dei-nodo/q4n-24-35-sc.gguf'`ndesde = 24`nhasta = 35`nsha256 = '$($sha['q4n-24-35-sc.gguf'])'`n"
    $txt += "[[nodos]]`nmultiaddr = '$dirC'`nruta = 'C:/Users/dei/dei-nodo/q4n-36-47.gguf'`ndesde = 36`nhasta = 47`nsha256 = '$($sha['q4n-36-47.gguf'])'`n"
    [IO.File]::WriteAllText($plan, $txt, $Utf8)
    $clave = Join-Path $Claves 'coord-4n.key'
    function Generar($tokens, $prompt, $archivo) {
        $ErrorActionPreference = 'Continue'
        $o = Join-Path $Salida $archivo
        Start-Process -FilePath $Dei -ArgumentList @('red', 'generar', '--plan', $plan, '--prompt', "`"$prompt`"", '--tokens', $tokens, '--formato', 'f32', '--hilos', $Hilos, '--clave', $clave) `
            -RedirectStandardOutput $o -RedirectStandardError "$o.err" -Wait -NoNewWindow
        $ult = Get-Content $o | Select-Object -Last 1
        if (-not $ult -or -not $ult.StartsWith('{')) { throw "generar ($archivo) no dejo JSON; ver $o.err" }
        Registrar "$archivo listo"
    }
    Generar 129 'The' 'calentamiento.out.txt'
    for ($r = 1; $r -le $Repeticiones; $r++) { Generar 129 'The' "rep-$r.out.txt" }
    Registrar "RAM libre principal tras reps: $(Ram)"
    Generar 32 'The three most important ideas in distributed computing are' 'tokens32.out.txt'
} finally {
    if ($local) { Stop-Process -Id $local.Id -Force -ErrorAction SilentlyContinue }
    & $Nodo -Accion matar
    Start-Sleep -Seconds 3
    foreach ($n in 'nodoB', 'nodoC') {
        & scp.exe -i 'C:\Users\Mateo\.ssh\dei_melina' -o BatchMode=yes "dei@169.254.12.28:C:/Users/dei/dei-nodo/$n.err" (Join-Path $Salida "$n.nodo.err")
    }
    Registrar "procesos dei en MELINA al final: $(& $Nodo -Accion estado | Out-String)"
}
'listo' | Set-Content (Join-Path $Salida 'FIN.txt')
