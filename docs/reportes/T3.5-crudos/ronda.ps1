# Ronda T3.5 en MELINA: muestreadores + nodo; termina cuando aparece C:\DEI\stop-t35.
param([string]$modo,[string]$id)
$d='C:\DEI'; $ps='powershell.exe'; $ErrorActionPreference='Continue'
Remove-Item "$d\stop-t35" -ErrorAction SilentlyContinue
$m = Start-Process $ps -ArgumentList '-NoProfile','-ExecutionPolicy','Bypass','-File',"$d\melina-mem.ps1","$d\ram-t35-$id.csv" -PassThru -WindowStyle Hidden
$p = Start-Process $ps -ArgumentList '-NoProfile','-ExecutionPolicy','Bypass','-File',"$d\melina-proc.ps1",'dei-t35',"$d\proc-t35-$id.csv" -PassThru -WindowStyle Hidden
$args2 = @('nodo','--relay','/ip4/192.168.1.85/tcp/4001/p2p/12D3KooWGSfyM4LKFvTg9n2YSyUpz4n7SkpfVUeU9EE2GXdBHn1e','--clave','C:\Users\dei\dei-nodo\fase2\melina.key','--mmap','--hilos','6')
if($modo -eq 'con'){ $args2 += @('--tope-ram-gb','10') }
$n = Start-Process 'C:\Users\dei\dei-nodo\fase2\dei-t35.exe' -ArgumentList $args2 -RedirectStandardError "$d\nodo-t35-$id.err" -RedirectStandardOutput "$d\nodo-t35-$id.out" -PassThru -WindowStyle Hidden
"$(Get-Date -f s) node pid=$($n.Id)" | Set-Content "$d\ronda-t35-$id.log"
while(-not (Test-Path "$d\stop-t35")){ Start-Sleep 1; if($n.HasExited){ "$(Get-Date -f s) NODO MURIO code=$($n.ExitCode)" | Add-Content "$d\ronda-t35-$id.log"; break } }
Stop-Process -Id $n.Id,$m.Id,$p.Id -Force -ErrorAction SilentlyContinue
"$(Get-Date -f s) fin" | Add-Content "$d\ronda-t35-$id.log"
