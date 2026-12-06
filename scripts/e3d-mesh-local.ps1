# E3d parte C, variante L: dos instancias de mesh-llm en la PC por loopback (el firewall no bloquea loopback), ambas CPU.
# Solo muestra que dice el planificador con dos nodos solo-CPU; NO es el reparto PC+MELINA ni se mide tok/s.
# Se mata solo por PID propio. Solo ASCII. Puertos 4190-4193 y 8170-8173.
param([Parameter(Mandatory)][string]$Salida, [int]$Minutos = 3, [string]$Gguf = 'Qwen3-30B-A3B-Q6_K.gguf',
      [string]$Bin = 'D:\dev\tmp\meshllm-e3d\x\mesh-bundle\mesh-llm.exe')
$ErrorActionPreference = 'Stop'
$env:TEMP = 'D:\dev\tmp'
$S = $Salida; New-Item -ItemType Directory -Force $S | Out-Null
$Utf8 = New-Object Text.UTF8Encoding($false)
function Log($t) { Add-Content (Join-Path $S 'sesion.log') ("{0} [L] {1}" -f (Get-Date -Format 's'), $t) }
$m = "D:\dev\modelos\$Gguf"
$a1 = @('serve', '--gguf', $m, '--mesh-name', 'e3d-local', '--disable-iroh-relays', '--bind-ip', '127.0.0.1', '--bind-port', '4190', '--ctx-size', '2048', '--parallel', '1',
        '--port', '8170', '--console', '8171', '--log-format', 'json', '--split', '--llama-flavor', 'cpu')
$o1 = Join-Path $S 'L1-pc.out'; $e1 = Join-Path $S 'L1-pc.err'; Remove-Item $o1, $e1 -EA 0
$p1 = Start-Process $Bin -ArgumentList $a1 -RedirectStandardOutput $o1 -RedirectStandardError $e1 -PassThru -WindowStyle Hidden
Log "instancia 1 pid $($p1.Id): $($a1 -join ' ')"
$p2 = $null
try {
    $tok = $null
    foreach ($i in 1..90) {
        Start-Sleep 1
        if (Test-Path $o1) { $l = Select-String -Path $o1 -Pattern '"event":"invite_token"' -List | Select-Object -First 1; if ($l) { $tok = ($l.Line | ConvertFrom-Json).token; break } }
        if ($p1.HasExited) { throw 'instancia 1 termino antes del token' }
    }
    if (-not $tok) { throw 'sin token en 90 s' }
    $tf = 'D:\dev\tmp\e3d-tokl.txt'; [IO.File]::WriteAllText($tf, $tok, $Utf8)
    $h2 = 'D:\dev\tmp\mesh2'; New-Item -ItemType Directory -Force $h2 | Out-Null
    $env:USERPROFILE = $h2; $env:HOME = $h2; $env:APPDATA = "$h2\appdata"; $env:LOCALAPPDATA = "$h2\local"
    New-Item -ItemType Directory -Force $env:APPDATA, $env:LOCALAPPDATA | Out-Null
    $env:MESH_LLM_EPHEMERAL_KEY = '1'   # la 1.a corrida fallo: "join rejected ... same node key"; identidad descartable para la 2.a instancia
    $a2 = @('serve', '--gguf', $m, '--join-file', $tf, '--disable-iroh-relays', '--bind-ip', '127.0.0.1', '--bind-port', '4191', '--ctx-size', '2048', '--parallel', '1',
            '--port', '8172', '--console', '8173', '--log-format', 'json', '--llama-flavor', 'cpu')
    $o2 = Join-Path $S 'L2-pc.out'; $e2 = Join-Path $S 'L2-pc.err'; Remove-Item $o2, $e2 -EA 0
    $p2 = Start-Process $Bin -ArgumentList $a2 -RedirectStandardOutput $o2 -RedirectStandardError $e2 -PassThru -WindowStyle Hidden
    Log "instancia 2 pid $($p2.Id)"
    $t0 = Get-Date
    while (((Get-Date) - $t0).TotalMinutes -lt $Minutos) {
        Start-Sleep 10
        $txt = Get-Content $o1 -Raw -EA 0
        if ($txt -match '"event":"fatal"') { Log 'fatal en instancia 1'; break }
        if ($p1.HasExited -or $p2.HasExited) { Log 'una instancia termino'; break }
    }
} finally {
    if ($p2) { Stop-Process -Id $p2.Id -Force -EA 0 }
    Stop-Process -Id $p1.Id -Force -EA 0; Start-Sleep 2
    Remove-Item 'D:\dev\tmp\e3d-tokl.txt' -EA 0
    Log "vivos: $((Get-Process -Id $p1.Id -EA 0 | Measure-Object).Count) $(if ($p2) { (Get-Process -Id $p2.Id -EA 0 | Measure-Object).Count })"
    'FIN' | Set-Content (Join-Path $S 'L-FIN.txt')
}
