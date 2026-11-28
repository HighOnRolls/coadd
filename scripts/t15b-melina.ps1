# T1.5b (Opus): corre EN MELINA. Pares A (llama-bench) / C (dei, modelo cargado UNA vez), 6 hilos, tg 128.
$ErrorActionPreference = 'Stop'
$R = 'C:\Users\dei\dei-nodo'; $Dir = "$R\t15b"; $M = "$R\Qwen3-30B-A3B-Q4_K_M.gguf"
New-Item -ItemType Directory -Force $Dir | Out-Null
Add-Type -AssemblyName Microsoft.VisualBasic
function Ram { [math]::Round((New-Object Microsoft.VisualBasic.Devices.ComputerInfo).AvailablePhysicalMemory / 1GB, 2) }
function Marca($id, $s) { "$((Get-Date).ToString('s')),$id,$([math]::Round($s,1)),$(Ram)" | Add-Content "$Dir\marcas.csv" }
function Corre($id, $exe, $args2) {
    $t0 = Get-Date
    $pr = Start-Process $exe -ArgumentList $args2 -PassThru -NoNewWindow -RedirectStandardOutput "$Dir\$id.json" -RedirectStandardError "$Dir\$id.err"
    $null = $pr.Handle; $pr.WaitForExit(); Marca $id ((Get-Date) - $t0).TotalSeconds
}
'hora,id,segundos,ram_libre_gb_despues' | Set-Content "$Dir\marcas.csv"
"RAM libre inicial GB: $(Ram)" | Set-Content "$Dir\ram-inicial.txt"
foreach ($i in 1, 2) {
    Corre "A$i" "$R\bin\llama-bench.exe" "-m $M -p 64 -n 128 -r 1 -t 6 -o json"
    Corre "C$i" "$R\dei.exe" "bloque medir --entero $M --tokens 128 --repeticiones 1 --hilos 6"
}
'FIN' | Set-Content "$Dir\FIN.txt"
