Set-Location C:\Users\dei\dei-nodo
(Get-FileHash .\Qwen3-30B-A3B-Q6_K.gguf -Algorithm SHA256).Hash
.\dei.exe bloque medir --help 2>&1 | Select-Object -First 30
.\bin\llama-bench.exe --version 2>&1 | Select-Object -First 4
.\t122master\llama-bench.exe --version 2>&1 | Select-Object -First 4
