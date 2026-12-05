cd D:\dev\tmp\f35
$orden='sin','con','con','sin'
for($i=0;$i -lt 4;$i++){ & powershell -NoProfile -ExecutionPolicy Bypass -File D:\dev\tmp\f35\ronda-pc.ps1 $orden[$i] ("{0}{1}" -f ($i+1),$orden[$i]); Start-Sleep 5 }
"CADENA FIN" | Add-Content D:\dev\tmp\f35\cadena.log
