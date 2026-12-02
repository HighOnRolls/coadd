# Armado y control del ensayo T2.7 (PC + MELINA, 3 procesos, MELINA por el relay).
# Uso: scripts/armar-t27.ps1 -Accion cortar|copiar|relay|nodoa|nodob|plan|servir|parar|matarb|estado
# Todo queda en $W; los logs (stderr de cada proceso) van a docs/reportes/T2.7-crudos/logs/.
param([Parameter(Mandatory = $true)][string]$Accion)
$ErrorActionPreference = 'Stop'
$repo = 'D:\dev\dei'
$W = 'D:\dev\tmp\t27w'
$DLOG = "$W\logs"   # se copian a docs/reportes/T2.7-crudos/logs al final
$MODELO = 'D:\dev\modelos\Qwen3-0.6B-Q8_0.gguf'
$MB = 'C:\Users\dei\dei-nodo\t27'
$IP_PC = '192.168.1.85'
$SSH = @('-n', '-i', 'C:\Users\Mateo\.ssh\dei_melina', '-o', 'ConnectTimeout=10', 'dei@192.168.1.166')
New-Item -ItemType Directory -Force $W, $DLOG | Out-Null

function Remoto([string]$texto) {
    $e = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($texto))
    & ssh @SSH "powershell -NoProfile -NonInteractive -EncodedCommand $e"
}
function Lanzar([string]$nombre, [string[]]$args_, [string]$log, [string]$exe = "$W\dei-t27.exe") {
    # Win32_Process.Create desprende el proceso del todo (Start-Process deja colgado al que llama
    # por los pipes heredados). cmd redirige stderr; el PID bueno es el del hijo de cmd.
    $q = ($args_ | ForEach-Object { '"' + $_ + '"' }) -join ' '
    $cmd = "cmd.exe /c `"`"$exe`" $q 2>`"$DLOG\$log.err`" 1>`"$DLOG\$log.out`"`""
    $r = Invoke-CimMethod -ClassName Win32_Process -MethodName Create -Arguments @{ CommandLine = $cmd }
    if ($r.ReturnValue -ne 0) { throw "Create dio $($r.ReturnValue)" }
    $hijo = $null
    for ($i = 0; $i -lt 50 -and -not $hijo; $i++) {
        Start-Sleep -Milliseconds 100
        $hijo = Get-CimInstance Win32_Process -Filter "ParentProcessId=$($r.ProcessId) AND Name='$(Split-Path $exe -Leaf)'" | Select-Object -First 1
    }
    if (-not $hijo) { throw "no aparecio el hijo de cmd $($r.ProcessId)" }
    Set-Content "$W\$nombre.pid" $hijo.ProcessId
    Write-Output "$nombre pid $($hijo.ProcessId)"
}
function EsperarLinea([string]$archivo, [string]$marca, [int]$seg) {
    $t = [Diagnostics.Stopwatch]::StartNew()
    while ($t.Elapsed.TotalSeconds -lt $seg) {
        if (Test-Path $archivo) {
            $l = Select-String -Path $archivo -Pattern ([regex]::Escape($marca)) -SimpleMatch:$false | Select-Object -Last 1
            if ($l) { return $l.Line }
        }
        Start-Sleep -Milliseconds 200
    }
    throw "no aparecio '$marca' en $archivo"
}

switch ($Accion) {
    'cortar' {
        Copy-Item "$(if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { "$repo\target" })\release\dei.exe" "$W\dei-t27.exe" -Force
        $cortes = @(@(0, 9, 'p-0-9-sc', $true), @(0, 13, 'p-0-13-sc', $true), @(10, 18, 'b-10-18', $false), @(14, 27, 'b-14-27', $false), @(19, 27, 'b-19-27', $false))
        foreach ($c in $cortes) {
            $a = @('bloque', 'cortar', '--modelo', $MODELO, '--desde', $c[0], '--hasta', $c[1], '--salida', "$W\$($c[2]).gguf")
            if ($c[3]) { $a += '--sin-cabeza' }
            & "$W\dei-t27.exe" @a
            if ($LASTEXITCODE -ne 0) { throw "cortar $($c[2]) fallo" }
        }
        Get-FileHash -Algorithm SHA256 "$W\dei-t27.exe", "$W\b-10-18.gguf", "$W\b-14-27.gguf", "$W\b-19-27.gguf" | ForEach-Object { "$($_.Hash.ToLower())  $(Split-Path $_.Path -Leaf)" } | Set-Content "$W\sha256-pc.txt"
        Get-Content "$W\sha256-pc.txt"
    }
    'copiar' {
        Remoto "New-Item -ItemType Directory -Force '$MB' | Out-Null"
        foreach ($f in 'dei-t27.exe', 'b-14-27.gguf', 'b-19-27.gguf') {
            & scp -i C:\Users\Mateo\.ssh\dei_melina "$W\$f" "dei@192.168.1.166:C:/Users/dei/dei-nodo/t27/$f"
        }
        Remoto "Get-FileHash -Algorithm SHA256 '$MB\dei-t27.exe','$MB\b-14-27.gguf','$MB\b-19-27.gguf' | ForEach-Object { `$_.Hash.ToLower() + '  ' + (Split-Path `$_.Path -Leaf) }" | Set-Content "$W\sha256-melina.txt"
        Get-Content "$W\sha256-melina.txt"
    }
    'relay' {
        Lanzar 'relay' @('relay', '--escuchar', '/ip4/0.0.0.0/tcp/4001', '--clave', "$W\relay.key") 'relay'
        Write-Output (EsperarLinea "$DLOG\relay.err" 'escuchando en ' 30)
    }
    'nodoa' {
        Lanzar 'nodoa' @('nodo', '--escuchar', '/ip4/127.0.0.1/tcp/0', '--hilos', '4', '--clave', "$W\a.key") 'nodoa'
        Write-Output (EsperarLinea "$DLOG\nodoa.err" 'escuchando en ' 30)
    }
    'nodob' {
        # B vive mientras viva esta sesion ssh (el sshd de MELINA mata a los hijos al cerrarse): se
        # lanza desprendida y su stderr queda en la PC. Misma clave => mismo PeerId.
        # $env:T27_RELAY = multiaddr del relay con /p2p/<id>.
        $logb = if ($env:T27_LOGB) { $env:T27_LOGB } else { 'nodob' }
        $remoto = "$MB\dei-t27.exe nodo --relay $env:T27_RELAY --solo-relay --hilos 4 --clave $MB\b.key"
        Lanzar 'nodob' @('-n', '-i', 'C:\Users\Mateo\.ssh\dei_melina', '-o', 'ServerAliveInterval=5', 'dei@192.168.1.166', "cmd /c $remoto") $logb (Get-Command ssh.exe).Source
    }
    'servir' {
        $logs = if ($env:T27_LOGS) { $env:T27_LOGS } else { 'servir' }
        Lanzar 'servir' (@('red', 'servir', '--plan', "$W\plan.toml", '--escuchar', '127.0.0.1:8080', '--hilos', '4', '--clave', "$W\servir.key",
            '--registro-caidas', "$DLOG\caidas.csv", '--calentar', '8', '--espera-caida', '10') + @($env:T27_SERVIR_EXTRA -split ' ' | Where-Object { $_ })) $logs
        # T2.7b: T27_SERVIR_EXTRA = argumentos extra de servir separados por espacio (p. ej. "--espera-vuelta 0").
    }
    'listob' {
        $logb = if ($env:T27_LOGB) { $env:T27_LOGB } else { 'nodob' }
        if (Select-String -Path "$DLOG\$logb.err" -Pattern 'p2p-circuit' -Quiet -ErrorAction SilentlyContinue) { 'LISTO' } else { 'no' }
    }
    'matarb' {
        # Solo el proceso de este ensayo (nombre dei-t27); la sesion ssh de B termina sola.
        Remoto "Get-Process -Name dei-t27 -ErrorAction SilentlyContinue | Stop-Process -Force"
    }
    'parar' {
        foreach ($n in 'servir', 'nodoa', 'relay', 'nodob') {
            if (Test-Path "$W\$n.pid") { Stop-Process -Id (Get-Content "$W\$n.pid") -Force -ErrorAction SilentlyContinue }
        }
        Remoto "Get-Process -Name dei-t27 -ErrorAction SilentlyContinue | Stop-Process -Force"
    }
    'estado' {
        Get-Process -Name dei-t27 -ErrorAction SilentlyContinue | Select-Object Name, Id
        Remoto "'melina: ' + @(Get-Process -Name dei-t27 -ErrorAction SilentlyContinue).Count + ' procesos dei-t27'"
    }
}
