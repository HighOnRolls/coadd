# T1.5c (Opus): corre EN MELINA. Igual que t15b pero con Q6_K (23,4 GB, 1,5x la RAM). Verifica sha256 antes.
# No arranca una corrida nueva despues de las 17:35 (MELINA libre antes de las 18:00).
$ErrorActionPreference = 'Stop'
$R = 'C:\Users\dei\dei-nodo'; $Dir = "$R\t15c"; $M = "$R\Qwen3-30B-A3B-Q6_K.gguf"
$Esperado = '0c1754eaf4514d9cb6aaf1a6a2c15cd496d56b8413843b2ea9328f215a5eb8ff'
New-Item -ItemType Directory -Force $Dir | Out-Null
$h = (Get-FileHash $M -Algorithm SHA256).Hash.ToLower()
"sha256 $h esperado $Esperado" | Set-Content "$Dir\sha256.txt"
if ($h -ne $Esperado) { 'SHA256 DISTINTO' | Set-Content "$Dir\FIN.txt"; exit 1 }
Add-Type -AssemblyName Microsoft.VisualBasic
function Ram { [math]::Round((New-Object Microsoft.VisualBasic.Devices.ComputerInfo).AvailablePhysicalMemory / 1GB, 2) }
function Marca($id, $s) { "$((Get-Date).ToString('s')),$id,$([math]::Round($s,1)),$(Ram)" | Add-Content "$Dir\marcas.csv" }
function Corre($id, $exe, $args2) {
    if ((Get-Date).TimeOfDay -gt [TimeSpan]'17:35:00') { "$id salteada por hora" | Add-Content "$Dir\marcas.csv"; return }
    $t0 = Get-Date
    $pr = Start-Process $exe -ArgumentList $args2 -PassThru -NoNewWindow -RedirectStandardOutput "$Dir\$id.json" -RedirectStandardError "$Dir\$id.err"
    $null = $pr.Handle
    if (-not $pr.WaitForExit(1500000)) { $pr.Kill(); "$id cortada a los 25 min" | Add-Content "$Dir\marcas.csv"; return }
    Marca $id ((Get-Date) - $t0).TotalSeconds
}
'hora,id,segundos,ram_libre_gb_despues' | Set-Content "$Dir\marcas.csv"
"RAM libre inicial GB: $(Ram)" | Set-Content "$Dir\ram-inicial.txt"
foreach ($i in 1, 2) {
    Corre "A$i" "$R\bin\llama-bench.exe" "-m $M -p 64 -n 128 -r 1 -t 6 -o json"
    Corre "C$i" "$R\dei.exe" "bloque medir --entero $M --tokens 128 --repeticiones 1 --hilos 6"
}
'FIN' | Set-Content "$Dir\FIN.txt"
