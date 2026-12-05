# T2.18: nodo real (dei.exe de main) con muestreador v2; se detiene cuando aparece C:\DEI\t218-N-parar.
$d='C:\DEI'; $mk="$d\t218-N-marcas.txt"; $cs="$d\t218-N-muestreo.csv"
Remove-Item $mk,$cs,"$d\t218-N-parar","$d\t218-N-nodo.log" -EA SilentlyContinue
Add-Content $mk 'INICIO_NODO'
$m=Start-Process powershell -ArgumentList '-NoProfile','-ExecutionPolicy','Bypass','-File',"$d\t218-muestreo2.ps1",'-Salida',$cs,'-Marcas',$mk -PassThru -WindowStyle Hidden
Start-Sleep 4
$n=Start-Process 'C:\Users\dei\dei-nodo\fase2\dei.exe' -ArgumentList 'nodo','--relay','/ip4/192.168.1.85/tcp/4001/p2p/12D3KooWGSfyM4LKFvTg9n2YSyUpz4n7SkpfVUeU9EE2GXdBHn1e','--clave','C:\Users\dei\dei-nodo\fase2\melina.key','--mmap','--hilos','6' -PassThru -WindowStyle Hidden -RedirectStandardError "$d\t218-N-nodo.log" -RedirectStandardOutput "$d\t218-N-nodo.out"
while(-not (Test-Path "$d\t218-N-parar")){ Start-Sleep 2; if(([IO.DriveInfo]'C').AvailableFreeSpace/1GB -lt 55){ Add-Content $mk 'ABORTADO_C_LIBRE'; break } ; if($n.HasExited){ Add-Content $mk 'NODO_MURIO'; break } }
Stop-Process $n.Id -Force -EA SilentlyContinue; Start-Sleep 4; Stop-Process $m.Id -Force -EA SilentlyContinue
