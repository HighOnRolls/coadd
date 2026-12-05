$K='C:\Users\Mateo\.ssh\dei_melina'; $H='dei@192.168.1.166'; $T='D:\dev\tmp\f311'
$orden='si','no','si','no','si','no'
for($i=0;$i -lt 6;$i++){
  $e="{0}{1}" -f ($i+1),$orden[$i]
  "$(Get-Date -f s) inicio $e" | Add-Content "$T\cadena-mb.log"
  & ssh -n -i $K $H "powershell -NoProfile -ExecutionPolicy Bypass -File C:\DEI\t311-mb.ps1 -Etiqueta $e -Modo $($orden[$i])" 2>$null
  foreach($s in "marcas.txt","muestreo.csv","llama.err","fin.txt"){ & scp -q -i $K "${H}:C:/DEI/t311-$e-$s" "$T\mb-$e-$s" 2>$null }
  Start-Sleep 5
}
"$(Get-Date -f s) CADENA FIN" | Add-Content "$T\cadena-mb.log"
