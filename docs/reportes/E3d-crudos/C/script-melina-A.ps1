$env:TEMP='C:\Users\dei\meshllm-e3d\tmp'
$p = Start-Process -FilePath 'C:\Users\dei\meshllm-e3d\mesh-bundle\mesh-llm.exe' -ArgumentList @('serve','--gguf','C:\Users\dei\dei-nodo\Qwen3-30B-A3B-Q6_K.gguf','--join-file','C:\Users\dei\meshllm-e3d\tok.txt','--disable-iroh-relays','--bind-ip','192.168.1.166','--bind-port','4190','--ctx-size','2048','--parallel','1','--port','8170','--console','8171','--log-format','json','--llama-flavor','cpu') -RedirectStandardOutput 'C:\Users\dei\meshllm-e3d\v-A.out' -RedirectStandardError 'C:\Users\dei\meshllm-e3d\v-A.err' -PassThru -WindowStyle Hidden
"$PID $($p.Id)" | Set-Content 'C:\Users\dei\meshllm-e3d\pids.txt'
$p.WaitForExit()
