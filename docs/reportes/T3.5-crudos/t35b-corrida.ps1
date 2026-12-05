# T2.18: corre dei-t35bmem.exe (secuencia de carga del nodo) con el muestreador y un vigia de espacio en C:.
param([string]$Etiqueta,[string]$Opciones='')
$d='C:\DEI'; $mk="$d\t35b-$Etiqueta-marcas.txt"; $cs="$d\t35b-$Etiqueta-muestreo.csv"
Remove-Item $mk,$cs -EA SilentlyContinue
$m=Start-Process powershell -ArgumentList '-NoProfile','-ExecutionPolicy','Bypass','-File',"$d\t35b-muestreo.ps1",'-Salida',$cs,'-Marcas',$mk -PassThru -WindowStyle Hidden
Start-Sleep 4
$b1='C:\Users\dei\dei-nodo\fase2\q6-18-35.gguf'; $b2='C:\Users\dei\dei-nodo\qwen6-18-47.gguf@u'
$args=@(); if($Opciones){$args+=$Opciones.Split(' ')}; $args+=@($b1,$b2,$b1,$b2)
$p=Start-Process 'C:\Users\dei\dei-nodo\fase2\dei-t35bmem.exe' -ArgumentList $args -PassThru -WindowStyle Hidden -RedirectStandardOutput $mk -RedirectStandardError "$d\t35b-$Etiqueta-llama.err"
$abortado=$false
while(-not $p.HasExited){
  Start-Sleep 2
  if(([IO.DriveInfo]'C').AvailableFreeSpace/1GB -lt 55){ Stop-Process $p.Id -Force; $abortado=$true; "ABORTADO: C: libre < 55 GB" | Add-Content $mk }
}
Start-Sleep 4; Stop-Process $m.Id -Force
"salida=$($p.ExitCode) abortado=$abortado"

