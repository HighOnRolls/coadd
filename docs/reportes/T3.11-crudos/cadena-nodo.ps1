$T='D:\dev\tmp\f311'
$orden='sin','con','con','sin'
for($i=0;$i -lt 4;$i++){ & powershell -NoProfile -ExecutionPolicy Bypass -File "$T\ronda-pc311.ps1" $orden[$i] ("{0}{1}" -f ($i+1),$orden[$i]); Start-Sleep 5 }
"CADENA FIN" | Add-Content "$T\cadena-nodo.log"
