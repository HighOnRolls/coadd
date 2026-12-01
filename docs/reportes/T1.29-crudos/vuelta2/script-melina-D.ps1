$env:TEMP='C:\Users\dei\t129\tmp'; $d='C:\Users\dei\t129'
$p = Start-Process -FilePath "$d\mesh-bundle\mesh-llm.exe" -ArgumentList @('serve','--gguf','C:\Users\dei\dei-nodo\Qwen3-30B-A3B-Q4_K_M.gguf','--join-file',"$d\tok.txt",'--disable-iroh-relays','--bind-ip','192.168.1.166','--bind-port','47800','--ctx-size','2048','--parallel','1','--port','9337','--console','3131','--log-format','json','--config','C:\Users\dei\t129\cfg.toml') -RedirectStandardOutput "$d\v2-D.out" -RedirectStandardError "$d\v2-D.err" -PassThru -WindowStyle Hidden
$p.WaitForExit()
