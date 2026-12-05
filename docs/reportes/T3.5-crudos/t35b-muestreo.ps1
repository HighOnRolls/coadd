# T2.18 v2: muestreo rapido (0,5 s) con PerformanceCounter + los 3 procesos con mas memoria privada; escribe cada muestra en el momento.
param([string]$Salida='C:\DEI\t218-muestreo.csv',[string]$Marcas='C:\DEI\t218-marcas.txt')
"hora,disponible_mb,comprometido_mb,limite_mb,pf_uso_pct,c_libre_gb,priv_mb,ws_mb,top3_privado,marca" | Set-Content $Salida
$cm=New-Object Diagnostics.PerformanceCounter 'Memoria','Bytes confirmados'
$cd=New-Object Diagnostics.PerformanceCounter 'Memoria','Bytes disponibles'
$cl=New-Object Diagnostics.PerformanceCounter 'Memoria','Límite de confirmación'
$cp=New-Object Diagnostics.PerformanceCounter 'Archivo de paginación','% de uso','_Total'
while($true){
  try{
    $libre=[math]::Round(([IO.DriveInfo]'C').AvailableFreeSpace/1GB,2)
    $ps=Get-Process
    $p=$ps | ? { $_.Name -eq 'dei-t35bmem' -or $_.Name -eq 'dei' } | select -First 1
    $priv=if($p){[math]::Round($p.PrivateMemorySize64/1MB)}else{0}
    $ws=if($p){[math]::Round($p.WorkingSet64/1MB)}else{0}
    $top=($ps | sort PrivateMemorySize64 -Descending | select -First 3 | % { "$($_.Name):$([math]::Round($_.PrivateMemorySize64/1MB))" }) -join ' '
    $mk=if(Test-Path $Marcas){(Get-Content $Marcas -Tail 1) -replace ',',';'}else{''}
    "{0},{1},{2},{3},{4},{5},{6},{7},{8},{9}" -f (Get-Date -f 'HH:mm:ss.f'),[math]::Round($cd.NextValue()/1MB),[math]::Round($cm.NextValue()/1MB),[math]::Round($cl.NextValue()/1MB),[math]::Round($cp.NextValue(),1),$libre,$priv,$ws,$top,$mk | Add-Content $Salida
  } catch { "$(Get-Date -f s),error,$($_.Exception.Message)" | Add-Content $Salida }
  Start-Sleep -Milliseconds 300
}