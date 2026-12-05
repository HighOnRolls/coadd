$T='D:\dev\tmp\f311'
while(-not (Select-String -Path "$T\ronda-1sin.log" -Pattern 'FIN$' -Quiet)){ Start-Sleep 5 }
Start-Sleep 5
$orden='con','sinsi','sin','con'
for($i=0;$i -lt 4;$i++){
  if(Test-Path "$T\parar-cadena"){ break }
  & powershell -NoProfile -ExecutionPolicy Bypass -File "$T\ronda-pc311.ps1" $orden[$i] ("{0}{1}" -f ($i+2),$orden[$i]); Start-Sleep 5 }
"CADENA FIN" | Add-Content "$T\cadena-nodo.log"
