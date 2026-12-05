# Muestrea RAM y paginacion de MELINA cada 1 s y escribe cada muestra en el momento.
param([string]$f='C:\DEI\ram-t35.csv')
"hora,disponible_mb,comprometido_mb,limite_comprometido_mb,pagefile_uso_pct,c_libre_gb" | Set-Content $f
$ctrs='\Memoria\Bytes disponibles','\Memoria\Bytes confirmados','\Memoria\Límite de confirmación','\Archivo de paginación(_Total)\% de uso'
while($true){
  try{
    $s=(Get-Counter $ctrs -ErrorAction Stop).CounterSamples
    $libre=[math]::Round(([IO.DriveInfo]'C').AvailableFreeSpace/1GB,2)
    "{0},{1},{2},{3},{4},{5}" -f (Get-Date -f s),[math]::Round($s[0].CookedValue/1MB),[math]::Round($s[1].CookedValue/1MB),[math]::Round($s[2].CookedValue/1MB),[math]::Round($s[3].CookedValue,1),$libre | Add-Content $f
  } catch { "$(Get-Date -f s),error,$($_.Exception.Message)" | Add-Content $f }
  Start-Sleep 1
}
