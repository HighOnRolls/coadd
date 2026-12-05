# Deriva el muestreador de T3.11 del de T2.18 (mismo codigo; cambia solo el nombre del proceso) y lo prueba 10 s.
$d='C:\DEI'
$t=Get-Content "$d\t218-muestreo2.ps1" -Raw
$t=$t.Replace("`$_.Name -eq 'dei-t218' -or `$_.Name -eq 'dei'","`$_.Name -eq 'dei-T3.11'")
if($t -notmatch "dei-T3.11"){ throw "no se pudo reemplazar el nombre" }
Set-Content "$d\t311-muestreo.ps1" $t
Remove-Item "$d\t311-prueba.csv","$d\t311-prueba.txt" -EA SilentlyContinue
$m=Start-Process powershell -ArgumentList '-NoProfile','-ExecutionPolicy','Bypass','-File',"$d\t311-muestreo.ps1",'-Salida',"$d\t311-prueba.csv",'-Marcas',"$d\t311-prueba.txt" -PassThru -WindowStyle Hidden
Start-Sleep 10; Stop-Process $m.Id -Force
(Get-Content "$d\t311-prueba.csv").Count
Get-Content "$d\t311-prueba.csv" -TotalCount 3
