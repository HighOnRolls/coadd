Set-Location C:\Users\dei\dei-nodo\t122master
.\llama-bench.exe --help 2>&1 | Select-Object -First 6
"exit $LASTEXITCODE"
(Get-Item C:\Users\dei\dei-nodo\Qwen3-30B-A3B-Q6_K.gguf).Length
