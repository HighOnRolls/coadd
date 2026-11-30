$ProgressPreference='SilentlyContinue'
$b='C:\Users\dei\dei-nodo'; $m="$b\Qwen3-30B-A3B-Q6_K.gguf"; $s="$b\t127-exp3"; New-Item -ItemType Directory -Force $s | Out-Null
function Una($nom,$proc,$cmd){
  $sam = Start-Process powershell -ArgumentList "-NoProfile -ExecutionPolicy Bypass -File $b\muestreo127.ps1 -Salida $s\$nom-mem.csv -Seg 420 -Proc $proc" -PassThru -WindowStyle Hidden
  cmd /c $cmd
  "$nom,$(Get-Date -Format o),$LASTEXITCODE" | Add-Content "$s\corridas.csv"
  Stop-Process -Id $sam.Id -Force
}
Una '01-A' 'llama-bench' "`"$b\bin\llama-bench.exe`" -m `"$m`" -p 0 -n 512 -r 2 -t 6 -o json > `"$s\01-A.json`" 2> `"$s\01-A.err`""
Una '02-B' 'dei-t127' "`"$b\dei-t127.exe`" bloque medir --entero `"$m`" --tokens 512 --repeticiones 1 --hilos 6 > `"$s\02-B.json`" 2> `"$s\02-B.err`""
'fin' | Set-Content "$s\FIN.txt"
