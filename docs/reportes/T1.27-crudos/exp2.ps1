$ProgressPreference='SilentlyContinue'
$b='C:\Users\dei\dei-nodo'; $m="$b\Qwen3-30B-A3B-Q6_K.gguf"; $s="$b\t127-exp2"; New-Item -ItemType Directory -Force $s | Out-Null
$v = @(@('auto','-lm auto'),@('mmap','-lm mmap'),@('dio','-lm dio'),@('repack0','--repack 0'),@('lazyoff','-lzm off'),@('auto2','-lm auto'))
$n=0
foreach ($x in $v) {
  if ((Get-Date).TimeOfDay -ge [TimeSpan]'17:30:00') { break }
  $n++; $o = "$s\0$n-$($x[0])-A"
  cmd /c "`"$b\bin\llama-bench.exe`" -m `"$m`" -p 0 -n 256 -r 3 -t 6 $($x[1]) -o json > `"$o.json`" 2> `"$o.err`""
  "$n,$($x[0]),$(Get-Date -Format o),$LASTEXITCODE" | Add-Content "$s\corridas.csv"
}
'fin' | Set-Content "$s\FIN.txt"
