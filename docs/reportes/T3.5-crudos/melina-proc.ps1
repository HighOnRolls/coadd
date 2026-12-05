# Working set y privado del proceso dei (por nombre dei-t35 o dei) cada 1 s; escribe cada muestra al momento.
param([string]$nombre='dei-t35',[string]$f='C:\DEI\proc-t35.csv')
"hora,pid,ws_mb,privado_mb" | Set-Content $f
while($true){
  $p = Get-Process -Name $nombre -ErrorAction SilentlyContinue | Select-Object -First 1
  if($p){ "{0},{1},{2},{3}" -f (Get-Date -f s),$p.Id,[math]::Round($p.WorkingSet64/1MB),[math]::Round($p.PrivateMemorySize64/1MB) | Add-Content $f }
  Start-Sleep 1
}
