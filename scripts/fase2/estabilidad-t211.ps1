# T2.11 parte 1 - Estabilidad de una hora, plan R3 (PC 0-17 + MELINA 18-35 + servidor 36-47), Q6. Solo ASCII.
# Se lanza con Start-Process (proceso independiente). El relay se arranca UNA vez, con los limites por defecto,
# y no se toca durante la hora. Nada en paralelo: el unico trafico es el de los pedidos.
# Uso: powershell -File scripts\fase2\estabilidad-t211.ps1 -Salida <carpeta de crudos> [-Minutos 60]
param([Parameter(Mandatory)][string]$Salida, [int]$Minutos = 60)
$ErrorActionPreference = 'Continue'
$env:TEMP = 'D:\dev\tmp'
$Utf8 = New-Object Text.UTF8Encoding($false)
$KM = 'C:\Users\Mateo\.ssh\dei_melina'; $IpM = '192.168.1.166'
$KS = 'D:\dev\dei-resultados\opus\hetzner_ed25519'; $IpS = '5.222.78.18'
$SshM = @('-q', '-i', $KM, '-o', 'BatchMode=yes', '-o', 'ServerAliveInterval=30')
$SshS = @('-q', '-i', $KS, '-o', 'BatchMode=yes', '-o', 'ServerAliveInterval=30')
$Dei = 'D:\dev\dei-resultados\fase2\dei.exe'
$RelayKey = 'D:\dev\dei-resultados\fase2\relay.key'
$PeerRelay = '12D3KooWGSfyM4LKFvTg9n2YSyUpz4n7SkpfVUeU9EE2GXdBHn1e'
$PeerMel = '12D3KooWK3iDt9iAuEBESrpQagXbMF4UPvqR8LCnDfVAP5BtMcDy'
$PeerSrv = '12D3KooWDkKBiqvXnFHdahfsFEDKxNPLEhircasw1Aqa7u1WHehU'
$RelayLan = "/ip4/192.168.1.85/tcp/4001/p2p/$PeerRelay"
$RelayPub = "/ip4/203.0.113.10/tcp/4001/p2p/$PeerRelay"
$RemM = 'C:\Users\dei\dei-nodo'; $DeiM = "$RemM\fase2\dei.exe"; $KeyM = "$RemM\fase2\melina.key"
$Repo = 'D:\dev\dei'
$D = $Salida; $L = Join-Path $D 'logs'; New-Item -ItemType Directory -Force $L | Out-Null
$Vacio = 'D:\dev\tmp\vacio.txt'; [IO.File]::WriteAllText($Vacio, '')
function Log($t) { Add-Content (Join-Path $D 'sesion.log') ("{0} {1}" -f (Get-Date -Format 's'), $t) }
function RemM-Ps([string]$ps) { $c = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($ps)); & ssh.exe -n @SshM "dei@$IpM" "powershell -NoProfile -EncodedCommand $c" 2>$null }
function RemS([string]$cmd) { & ssh.exe -n @SshS "root@$IpS" $cmd }
function Espera-Linea([string]$f, [string]$patron, [int]$seg) {
    foreach ($i in 1..$seg) {
        if (Test-Path $f) { $l = Get-Content $f | Where-Object { $_ -like $patron } | Select-Object -First 1; if ($l) { return $l } }
        Start-Sleep 1
    }
    throw "no aparecio '$patron' en $f"
}
$relay = $null; $nm = $null; $servir = $null
try {
    Log "inicio; dei PC $((Get-FileHash $Dei).Hash); procesos MELINA: $(RemM-Ps 'Get-Process dei*,llama* -EA 0 | Stop-Process -Force; Start-Sleep 2; (Get-Process dei*,llama* -EA 0 | Measure-Object).Count'); servidor: $(RemS 'pkill -x dei; sleep 2; pgrep -x dei | wc -l')"
    Get-Process dei -EA 0 | Stop-Process -Force; Start-Sleep 2
    # Relay: limites por defecto (4 GiB y 2 h por circuito), como lo dejo T2.9; se arranca una sola vez.
    $e = Join-Path $L 'relay.err'
    $relay = Start-Process $Dei -ArgumentList @('relay', '--escuchar', '/ip4/0.0.0.0/tcp/4001', '--clave', $RelayKey) -RedirectStandardOutput (Join-Path $L 'relay.out') -RedirectStandardError $e -NoNewWindow -PassThru
    Espera-Linea $e 'escuchando en *' 30 | Out-Null
    Log "relay arrancado pid $($relay.Id) (limites por defecto); puerto 4001 visto desde el servidor: $(RemS "timeout 5 bash -c '</dev/tcp/203.0.113.10/4001' && echo ABIERTO || echo CERRADO")"
    # MELINA (por SSH, igual que T2.10)
    $em = Join-Path $L 'nodo-melina.err'
    $nm = Start-Process ssh.exe -ArgumentList ($SshM + @("dei@$IpM", "cmd /c $DeiM nodo --relay $RelayLan --clave $KeyM --hilos 6 --mmap")) -RedirectStandardInput $Vacio -RedirectStandardOutput (Join-Path $L 'nodo-melina.out') -RedirectStandardError $em -PassThru -WindowStyle Hidden
    Espera-Linea $em '*p2p-circuit*' 300 | Out-Null
    Log "nodo MELINA listo"
    Log "nodo servidor: $((RemS "bash ~/dei-fase2/servidor-nodo.sh '$RelayPub'") -join ' ')"
    # Plan R3 (sin respaldos, igual que el R3 de T2.10): las fallas se ven como fallas y no como un paso al respaldo.
    $pm = "'$RelayLan/p2p-circuit/p2p/$PeerMel'"; $ps = "'$RelayLan/p2p-circuit/p2p/$PeerSrv'"
    $plan = Join-Path $D 'plan-R3.toml'
    $txt = "modelo = 'D:/dev/modelos/Qwen3-30B-A3B-Q6_K.gguf'`n[primer_bloque]`nruta = 'D:/dev/modelos/bloques/qwen6-0-17-sc.gguf'`nhasta = 17`n" +
        "[[nodos]]`nmultiaddr = $pm`nruta = 'C:/Users/dei/dei-nodo/fase2/q6-18-35.gguf'`ndesde = 18`nhasta = 35`nsha256 = 'ed27c1cfa524cd09a7f3b03ccf9e37948455623addc8aa0edceb7d763ad1fee1'`n" +
        "[[nodos]]`nmultiaddr = $ps`nruta = '/root/dei-fase2/bloques/q6-36-47.gguf'`ndesde = 36`nhasta = 47`nsha256 = '200714605458a7f34f5244503c4ebe8fe570257d7546f57937031f6567d34185'`n"
    [IO.File]::WriteAllText($plan, $txt, $Utf8)
    $servir = Start-Process $Dei -ArgumentList @('red', 'servir', '--plan', $plan, '--escuchar', '127.0.0.1:8080', '--hilos', '4', '--clave', 'D:\dev\tmp\t210-coord.key', '--registro-caidas', (Join-Path $L 'caidas.csv'), '--calentar', '8', '--espera-caida', '10', '--mmap') -RedirectStandardOutput (Join-Path $L 'servir-est.out') -RedirectStandardError (Join-Path $L 'servir-est.err') -NoNewWindow -PassThru
    $ok = $false
    foreach ($i in 1..180) {
        Start-Sleep 5
        if ($servir.HasExited) { break }
        if ((& curl.exe -s -m 4 -o NUL -w '%{http_code}' http://127.0.0.1:8080/health) -eq '200') { $ok = $true; break }
    }
    if (-not $ok) { Log 'servir no llego a /health'; throw 'sin health' }
    Log "servir listo (health 200); empieza la hora"
    & python -I "$Repo\scripts\fase2\estabilidad-t211.py" correr --crudos $D --minutos $Minutos 2>&1 | Out-File (Join-Path $L 'estabilidad.out') -Encoding utf8
    Log "fin de la hora"
} catch { Log "ERROR: $_" }
finally {
    if ($servir) { Stop-Process -Id $servir.Id -Force -EA 0 }
    if ($nm) { Stop-Process -Id $nm.Id -Force -EA 0 }
    Log "tras parar: MELINA $(RemM-Ps 'Get-Process dei*,llama* -EA 0 | Stop-Process -Force; Start-Sleep 2; (Get-Process dei*,llama* -EA 0 | Measure-Object).Count'); servidor $(RemS 'bash ~/dei-fase2/servidor-parar.sh >/dev/null 2>&1; sleep 1; pgrep -x dei | wc -l')"
    & scp.exe -q @SshS "root@${IpS}:/root/dei-fase2/nodo.log" (Join-Path $L 'nodo-servidor.err')
    if ($relay) { Stop-Process -Id $relay.Id -Force -EA 0 }
    Start-Sleep 2
    Log "procesos dei/llama en la PC: $((Get-Process dei*,llama* -EA 0 | Measure-Object).Count)"
    'FIN' | Set-Content (Join-Path $D 'FIN-ESTABILIDAD.txt')
}
