# T3.11 en MELINA: memoria_bloques con 18-47 (archivo frio) con --prefetch $Modo; muestreo 0,3 s; vigia de C:.
param([string]$Etiqueta,[string]$Modo)
$d='C:\DEI'; $mk="$d\t311-$Etiqueta-marcas.txt"; $cs="$d\t311-$Etiqueta-muestreo.csv"
Remove-Item $mk,$cs -EA SilentlyContinue
# Expulsa del cache el bloque leyendo el modelo entero (25 GB) para que la carga sea en frio.
$g='C:\Users\dei\dei-nodo\Qwen3-30B-A3B-Q6_K.gguf'; $b=New-Object byte[] (1MB)
$f=[IO.File]::Open($g,'Open','Read','Read',1MB); while($f.Read($b,0,$b.Length) -gt 0){}; $f.Close()
$libre0=[math]::Round(([IO.DriveInfo]'C').AvailableFreeSpace/1GB,2)
$m=Start-Process powershell -ArgumentList '-NoProfile','-ExecutionPolicy','Bypass','-File',"$d\t311-muestreo.ps1",'-Salida',$cs,'-Marcas',$mk -PassThru -WindowStyle Hidden
Start-Sleep 4
$p=Start-Process 'C:\Users\dei\dei-nodo\fase2\dei-T3.11-mb.exe' -ArgumentList '--prefetch',$Modo,'C:\Users\dei\dei-nodo\qwen6-18-47.gguf@u' -PassThru -WindowStyle Hidden -RedirectStandardOutput $mk -RedirectStandardError "$d\t311-$Etiqueta-llama.err"
$abortado=$false
while(-not $p.HasExited){ Start-Sleep 2; if(([IO.DriveInfo]'C').AvailableFreeSpace/1GB -lt 55){ Stop-Process $p.Id -Force; $abortado=$true; "ABORTADO: C: libre < 55 GB" | Add-Content $mk } }
Start-Sleep 4; Stop-Process $m.Id -Force
"salida=$($p.ExitCode) abortado=$abortado c_libre_inicio=$libre0" | Set-Content "$d\t311-$Etiqueta-fin.txt"
