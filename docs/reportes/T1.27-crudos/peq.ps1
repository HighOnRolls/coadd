$ProgressPreference='SilentlyContinue'
$b='C:\Users\dei\dei-nodo'; $m="$b\Qwen3-0.6B-Q8_0.gguf"; $s="$b\t127-peq"; New-Item -ItemType Directory -Force $s | Out-Null
foreach ($i in 1..3) {
  cmd /c "`"$b\bin\llama-bench.exe`" -m `"$m`" -p 0 -n 256 -r 4 -t 6 -o json > `"$s\0$i-A.json`" 2> `"$s\0$i-A.err`""
  cmd /c "`"$b\dei-t127.exe`" bloque medir --entero `"$m`" --tokens 256 --repeticiones 3 --hilos 6 > `"$s\0$i-B.json`" 2> `"$s\0$i-B.err`""
}
'fin' | Set-Content "$s\FIN.txt"
