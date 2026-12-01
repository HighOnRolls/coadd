# T1.39 (corre en la PC; lanzar con Start-Process). A: Q6 5 vueltas R/R-FA/S. B1: gpt-oss R5/S1 5 vueltas. Corte 7-35 en MELINA. B2: R6/S1 3 vueltas.
# Los planes (plantillas con {DIR}) estan en scripts/planes-t139/. Solo ASCII.
$ErrorActionPreference = 'Continue'
$env:TEMP = 'D:\dev\tmp'
$C = 'D:\dev\dei\docs\reportes\T1.39-crudos'; $P = 'D:\dev\dei\scripts\planes-t139'
$k = 'C:\Users\Mateo\.ssh\dei_melina'; $ip = '192.168.1.166'; $rem = 'C:\Users\dei\dei-nodo'
$com = @{ Ip = $ip; Llave = $k; DeiLocal = 'D:\dev\cargo-target\release\dei.exe'; DeiRemoto = "$rem\dei-t139.exe"; ClaveCoord = 'D:\dev\tmp\t139-coord.key' }
New-Item -ItemType Directory -Force $C | Out-Null
function Ps-Remoto([string]$ps) { $e = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($ps)); & ssh.exe -n -q -i $k -o BatchMode=yes -o ServerAliveInterval=30 "dei@$ip" "powershell -NoProfile -EncodedCommand $e" 2>$null }
$gb = @{ ArgsNodo = "--hilos 6 --mmap --sin-repack --bloques $rem\bloques-t130"; ArgsCoord = '--sin-repack'; HerramientaSola = 'srv'; ModeloSola = "$rem\gpt-oss-120b-MXFP4.gguf"; Tokens = 128 }
& D:\dev\dei\scripts\medir-puerta.ps1 @com -PlanBase "$P\q6.toml" -ModeloSola "$rem\Qwen3-30B-A3B-Q6_K.gguf" -HerramientaSola dei -Tokens 256 -Vueltas 5 -Configs 'R,R-FA,S' -ArgsNodo '--hilos 6 --mmap' -Salida "$C\A" -Tope '2026-12-01T20:40:00'
& D:\dev\dei\scripts\medir-puerta.ps1 @com @gb -PlanBase "$P\g5.toml" -Vueltas 5 -Configs 'R5,S1' -Salida "$C\B1" -Tope '2026-12-01T21:25:00'
$t = Get-Date
$o = Ps-Remoto "Get-Process dei*,llama* -EA 0 | Stop-Process -Force; Remove-Item $rem\gptoss-6-35.gguf -Force; & $rem\dei-t139.exe bloque cortar --modelo $rem\gpt-oss-120b-MXFP4.gguf --desde 7 --hasta 35 --salida $rem\gptoss-7-35.gguf 2>&1 | Select-Object -Last 3; (Get-Item $rem\gptoss-7-35.gguf).Length; (Get-FileHash $rem\gptoss-7-35.gguf -Algorithm SHA256).Hash.ToLower()"
Set-Content "$C\corte.log" ("{0} corte 7-35 ({1:F0} s):`n{2}" -f (Get-Date -Format 's'), ((Get-Date) - $t).TotalSeconds, ($o -join "`n"))
$sha7 = ($o | Select-Object -Last 1).Trim()
if ($sha7 -match '^[0-9a-f]{64}$') {
    $g6 = (Get-Content "$P\g6.toml" -Raw).Replace('{SHA7}', $sha7)
    New-Item -ItemType Directory -Force "$C\B2" | Out-Null; Set-Content "$C\B2\g6-plan-con-sha.toml" $g6
    $tmp = 'D:\dev\tmp\t139\g6.toml'; New-Item -ItemType Directory -Force 'D:\dev\tmp\t139' | Out-Null; [IO.File]::WriteAllText($tmp, $g6, (New-Object Text.UTF8Encoding($false)))
    & D:\dev\dei\scripts\medir-puerta.ps1 @com @gb -PlanBase $tmp -Vueltas 3 -Configs 'R6,S1' -Salida "$C\B2" -Tope '2026-12-01T22:05:00'
} else { Add-Content "$C\corte.log" 'CORTE FALLO: no hay sha; B2 no corre' }
'FIN' | Set-Content "$C\FIN-TOTAL.txt"