param([string]$modo,[string]$id)
$T='D:\dev\tmp\f311'; $K='C:\Users\Mateo\.ssh\dei_melina'; $H='dei@192.168.1.166'; $L="$T\ronda-$id.log"
function Log($t){ "$(Get-Date -f s) $t" | Add-Content $L }
Log "inicio modo=$modo"
$ssh = Start-Process ssh -ArgumentList "-n -i $K $H `"powershell -NoProfile -ExecutionPolicy Bypass -File C:\DEI\ronda311.ps1 -modo $modo -id $id`"" -PassThru -WindowStyle Hidden
Start-Sleep 60
Log "arranca servir"
$t0=Get-Date
$s = Start-Process D:\dev\cargo-target-f3\release\dei.exe -ArgumentList 'red','servir','--plan','D:\dev\tmp\f2\plan-2nodos.toml','--escuchar','127.0.0.1:8080','--hilos','4','--clave','D:\dev\tmp\f2seco\servir.key','--calentar','8','--espera-caida','10','--mmap' -RedirectStandardOutput "$T\servir-$id.out" -RedirectStandardError "$T\servir-$id.err" -WindowStyle Hidden -PassThru
$ok=$false; for($i=0;$i -lt 120;$i++){ try{ Invoke-RestMethod http://127.0.0.1:8080/health -TimeoutSec 3 | Out-Null; $ok=$true; break }catch{ Start-Sleep 5 } }
Log ("health=$ok carga_s={0:N1}" -f ((Get-Date)-$t0).TotalSeconds)
if($ok){ & python -I "$T\c311-pedidos.py" $id > "$T\ped-$id.out" 2>&1 }
Log "fin pedidos"
Stop-Process -Id $s.Id -Force -ErrorAction SilentlyContinue
& ssh -n -i $K $H "powershell -NoProfile -Command New-Item -Force C:\DEI\stop-t311 | Out-Null" 2>$null
$null = $ssh.WaitForExit(40000)
if(-not $ssh.HasExited){ Stop-Process -Id $ssh.Id -Force }
Start-Sleep 3
foreach($f in "nodo-$id-muestreo.csv","nodo-$id.err","nodo-$id-ronda.log"){ & scp -q -i $K "${H}:C:/DEI/t311-$f" "$T\$f" 2>$null }
Log "FIN"
