# E3d parte C: intento de mesh-llm (ultima version) repartido PC (host) + MELINA (join), Qwen3-30B-A3B Q6_K, solo CPU.
# Una variante por llamada. Se mata solo por PID propio (mesh-llm de la PC, ssh y mesh-llm/powershell de MELINA via archivo de PIDs).
# Uso: e3d-mesh.ps1 -Nombre A -Salida <carpeta> [-PcCpu] [-MelinaCpu] [-Config <toml>] [-Lock <json>] [-Minutos 4]
# Solo ASCII. Puertos 4190-4199 / 8170-8179 de la spec.
param([Parameter(Mandatory)][string]$Nombre, [Parameter(Mandatory)][string]$Salida, [switch]$MelinaCpu, [switch]$PcCpu,
      [string]$Config = '', [string]$Lock = '', [int]$Minutos = 4, [string]$Gguf = 'Qwen3-30B-A3B-Q6_K.gguf',
      [string]$BinPc = 'D:\dev\tmp\meshllm-e3d\x\mesh-bundle\mesh-llm.exe', [string]$IpPc = '192.168.1.85')
$ErrorActionPreference = 'Stop'
$env:TEMP = 'D:\dev\tmp'
$S = $Salida; New-Item -ItemType Directory -Force $S | Out-Null
$Ip = '192.168.1.166'; $Llave = 'C:\Users\Mateo\.ssh\dei_melina'; $R = 'C:\Users\dei\meshllm-e3d'
$SshA = @('-q', '-i', $Llave, '-o', 'BatchMode=yes')
$Utf8 = New-Object Text.UTF8Encoding($false)
$Vacio = 'D:\dev\tmp\vacio.txt'; [IO.File]::WriteAllText($Vacio, '')
function Log($t) { Add-Content (Join-Path $S 'sesion.log') ("{0} [{1}] {2}" -f (Get-Date -Format 's'), $Nombre, $t) }
function Remoto-Ps([string]$ps) { $c = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($ps)); & ssh.exe -n @SshA "dei@$Ip" "powershell -NoProfile -EncodedCommand $c" }
$argsPc = @('serve', '--gguf', "D:\dev\modelos\$Gguf", '--mesh-name', 'e3d-privada', '--disable-iroh-relays', '--bind-ip', $IpPc, '--bind-port', '4190',
            '--ctx-size', '2048', '--parallel', '1', '--port', '8170', '--console', '8171', '--log-format', 'json', '--split')
if ($Lock) { $argsPc += @('--split-topology-lock', $Lock) }
if ($Config) { $argsPc += @('--config', $Config) }
if ($PcCpu) { $argsPc += @('--llama-flavor', 'cpu') }
$out = Join-Path $S "$Nombre-pc.out"; $err = Join-Path $S "$Nombre-pc.err"; Remove-Item $out, $err -EA 0
$pc = Start-Process $BinPc -ArgumentList $argsPc -RedirectStandardOutput $out -RedirectStandardError $err -PassThru -WindowStyle Hidden
Log "PC mesh-llm pid $($pc.Id): $($argsPc -join ' ')"
$ssh = $null; $pidsRemotos = ''
try {
    $tok = $null
    foreach ($i in 1..90) {
        Start-Sleep 1
        if (Test-Path $out) { $l = Select-String -Path $out -Pattern '"event":"invite_token"' -List | Select-Object -First 1; if ($l) { $tok = ($l.Line | ConvertFrom-Json).token; break } }
        if ($pc.HasExited) { throw 'mesh-llm de la PC termino antes del token' }
    }
    if (-not $tok) { throw 'sin token de invitacion en 90 s' }
    $tf = 'D:\dev\tmp\e3d-tok.txt'; [IO.File]::WriteAllText($tf, $tok, $Utf8)
    & scp.exe @SshA $tf "dei@${Ip}:C:/Users/dei/meshllm-e3d/tok.txt"
    $mArgs = "'serve','--gguf','C:\Users\dei\dei-nodo\$Gguf','--join-file','$R\tok.txt','--disable-iroh-relays','--bind-ip','$Ip','--bind-port','4190','--ctx-size','2048','--parallel','1','--port','8170','--console','8171','--log-format','json'"
    if ($Config) { & scp.exe @SshA $Config "dei@${Ip}:C:/Users/dei/meshllm-e3d/cfg.toml"; $mArgs += ",'--config','$R\cfg.toml'" }
    if ($MelinaCpu) { $mArgs += ",'--llama-flavor','cpu'" }
    $g = "`$env:TEMP='$R\tmp'`n`$p = Start-Process -FilePath '$R\mesh-bundle\mesh-llm.exe' -ArgumentList @($mArgs) -RedirectStandardOutput '$R\v-$Nombre.out' -RedirectStandardError '$R\v-$Nombre.err' -PassThru -WindowStyle Hidden`n`"`$PID `$(`$p.Id)`" | Set-Content '$R\pids.txt'`n`$p.WaitForExit()`n"
    $gf = "D:\dev\tmp\e3d-m-$Nombre.ps1"; [IO.File]::WriteAllText($gf, $g, $Utf8)
    & scp.exe @SshA $gf "dei@${Ip}:C:/Users/dei/meshllm-e3d/m.ps1"
    Copy-Item $gf (Join-Path $S "script-melina-$Nombre.ps1")
    $ssh = Start-Process ssh.exe -ArgumentList ($SshA + @("dei@$Ip", "powershell -NoProfile -ExecutionPolicy Bypass -File $R\m.ps1")) -RedirectStandardInput $Vacio -RedirectStandardOutput (Join-Path $S "$Nombre-ssh.out") -RedirectStandardError (Join-Path $S "$Nombre-ssh.err") -PassThru -WindowStyle Hidden
    Log 'MELINA join lanzado'
    $t0 = Get-Date; $fin = $false
    while (-not $fin -and ((Get-Date) - $t0).TotalMinutes -lt $Minutos) {
        Start-Sleep 10
        $txt = if (Test-Path $out) { Get-Content $out -Raw -EA 0 } else { '' }
        if ($txt -match '"event":"fatal"') { $fin = $true; Log 'fatal en PC' }
        if ($pc.HasExited) { $fin = $true; Log 'PC termino' }
        try { $st = (Invoke-WebRequest -UseBasicParsing -TimeoutSec 4 http://127.0.0.1:8171/api/status).Content; Set-Content (Join-Path $S "$Nombre-status-ultimo.json") $st } catch {}
        try { $m = (Invoke-WebRequest -UseBasicParsing -TimeoutSec 4 http://127.0.0.1:8170/v1/models).Content; if ($m -match '"id"') { Log 'API de modelos responde'; $fin = $true } } catch {}
    }
    Log "fin de espera tras $([math]::Round(((Get-Date)-$t0).TotalMinutes,1)) min"
} finally {
    if ($ssh) { Stop-Process -Id $ssh.Id -Force -EA 0 }
    Stop-Process -Id $pc.Id -Force -EA 0; Start-Sleep 2
    $pidsRemotos = ((Remoto-Ps "if (Test-Path $R\pids.txt) { Get-Content $R\pids.txt }") -join ' ').Trim()
    Log "PIDs remotos (powershell mesh-llm): $pidsRemotos"
    if ($pidsRemotos) {
        $lista = ($pidsRemotos -split '\s+' | Where-Object { $_ -match '^\d+$' }) -join ','
        if ($lista) { Log "tras matar por PID, vivos: $(Remoto-Ps "Stop-Process -Id $lista -Force -EA 0; Start-Sleep 2; (Get-Process -Id $lista -EA 0 | Measure-Object).Count")" }
    }
    Remoto-Ps "Remove-Item $R\pids.txt -EA 0" | Out-Null
    & scp.exe @SshA "dei@${Ip}:C:/Users/dei/meshllm-e3d/v-$Nombre.out" (Join-Path $S "$Nombre-melina.out")
    & scp.exe @SshA "dei@${Ip}:C:/Users/dei/meshllm-e3d/v-$Nombre.err" (Join-Path $S "$Nombre-melina.err")
    Remove-Item 'D:\dev\tmp\e3d-tok.txt' -EA 0
    'FIN' | Set-Content (Join-Path $S "$Nombre-FIN.txt")
}
