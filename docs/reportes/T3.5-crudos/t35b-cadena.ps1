$d='C:\DEI'; Remove-Item "$d\t35b-cadena2.log" -EA SilentlyContinue
foreach($x in @(@('5con','--tope-ram-gb 10'),@('6con','--tope-ram-gb 10'),@('7sin',''))){
  "$(Get-Date -f s) inicio $($x[0])" | Add-Content "$d\t35b-cadena2.log"
  $r = & powershell -NoProfile -ExecutionPolicy Bypass -File "$d\t35b-corrida.ps1" $x[0] -Opciones $x[1]
  "$(Get-Date -f s) fin $($x[0]) $r" | Add-Content "$d\t35b-cadena2.log"
  Start-Sleep 5
}
"CADENA FIN" | Add-Content "$d\t35b-cadena2.log"
