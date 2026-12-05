# Ronda T3.11 en MELINA: expulsa el cache, muestrea (0,3 s) y corre el nodo; termina cuando aparece C:\DEI\stop-t311.
param([string]$modo,[string]$id)
$d='C:\DEI'; $ErrorActionPreference='Continue'
Remove-Item "$d\stop-t311" -ErrorAction SilentlyContinue
$g='C:\Users\dei\dei-nodo\Qwen3-30B-A3B-Q6_K.gguf'; $b=New-Object byte[] (1MB)
$f=[IO.File]::Open($g,'Open','Read','Read',1MB); while($f.Read($b,0,$b.Length) -gt 0){}; $f.Close()
$m = Start-Process powershell.exe -ArgumentList '-NoProfile','-ExecutionPolicy','Bypass','-File',"$d\t311-muestreo.ps1",'-Salida',"$d\t311-nodo-$id-muestreo.csv",'-Marcas',"$d\t311-nodo-$id-marcas.txt" -PassThru -WindowStyle Hidden
$a = @('nodo','--relay','/ip4/192.168.1.85/tcp/4001/p2p/12D3KooWGSfyM4LKFvTg9n2YSyUpz4n7SkpfVUeU9EE2GXdBHn1e','--clave','C:\Users\dei\dei-nodo\fase2\melina.key','--mmap','--hilos','6','--prefetch',$(if($modo -eq 'sinsi'){'si'}else{'auto'}))
if($modo -eq 'con'){ $a += @('--tope-ram-gb','6') }
$n = Start-Process 'C:\Users\dei\dei-nodo\fase2\dei-T3.11.exe' -ArgumentList $a -RedirectStandardError "$d\t311-nodo-$id.err" -RedirectStandardOutput "$d\t311-nodo-$id.out" -PassThru -WindowStyle Hidden
"$(Get-Date -f s) node pid=$($n.Id) c_libre=$([math]::Round(([IO.DriveInfo]'C').AvailableFreeSpace/1GB,2))" | Set-Content "$d\t311-nodo-$id-ronda.log"
while(-not (Test-Path "$d\stop-t311")){ Start-Sleep 1; if($n.HasExited){ "$(Get-Date -f s) NODO MURIO code=$($n.ExitCode)" | Add-Content "$d\t311-nodo-$id-ronda.log"; break } }
Stop-Process -Id $n.Id,$m.Id -Force -ErrorAction SilentlyContinue
"$(Get-Date -f s) fin c_libre=$([math]::Round(([IO.DriveInfo]'C').AvailableFreeSpace/1GB,2))" | Add-Content "$d\t311-nodo-$id-ronda.log"
