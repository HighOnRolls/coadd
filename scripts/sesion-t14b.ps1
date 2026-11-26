# T1.4b: corre EN MELINA. Fase 'pares': A,B,A,B,A,B. Fase 'extra': A0 (exacto 24/11) y B x3 seguidas.
# Cada corrida deja su crudo completo (json/err) en $Dir y una linea en marcas.csv al terminar.
param([string]$Fase = 'pares')
$ErrorActionPreference = 'Stop'
$R = 'C:\Users\dei\dei-nodo'; $Dir = "$R\t14b"; $M = "$R\Qwen3-30B-A3B-Q4_K_M.gguf"
New-Item -ItemType Directory -Force $Dir | Out-Null
Add-Type -AssemblyName Microsoft.VisualBasic
function Ram { [math]::Round((New-Object Microsoft.VisualBasic.Devices.ComputerInfo).AvailablePhysicalMemory / 1GB, 2) }
function Marca($id, $s) { "$((Get-Date).ToString('s')),$id,$([math]::Round($s,1)),$(Ram)" | Add-Content "$Dir\marcas.csv" }
function A($id, $p, $n, $rep, $t) {
    $t0 = Get-Date
    $pr = Start-Process "$R\bin\llama-bench.exe" -ArgumentList "-m $M -p $p -n $n -r $rep -t $t -o json" -PassThru -NoNewWindow -RedirectStandardOutput "$Dir\$id.json" -RedirectStandardError "$Dir\$id.err"
    $null = $pr.Handle; $pr.WaitForExit(); Marca $id ((Get-Date) - $t0).TotalSeconds
}
function B($id) {
    $t0 = Get-Date
    $pr = Start-Process "$R\dei.exe" -ArgumentList "bloque medir --entero $M --bloques $M --tokens 128 --repeticiones 1 --hilos 4" -PassThru -NoNewWindow -RedirectStandardOutput "$Dir\$id.json" -RedirectStandardError "$Dir\$id.err"
    $null = $pr.Handle; $pr.WaitForExit(); Marca $id ((Get-Date) - $t0).TotalSeconds
}
if (-not (Test-Path "$Dir\marcas.csv")) { 'hora,id,segundos,ram_libre_gb_despues' | Set-Content "$Dir\marcas.csv" }
"RAM libre inicial GB: $(Ram) ($Fase)" | Add-Content "$Dir\ram-inicial.txt"
if ($Fase -eq 'pares') {
    foreach ($i in 1, 2, 3) { A "A$i" 64 128 1 6; B "B$i" }
} else {
    A 'A0-exacto-24-11' 64 32 5 6
    foreach ($i in 1, 2) { B "Bseguida$i" }   # 2 y no 3: tope de tiempo de la spec
}
'FIN' | Set-Content "$Dir\FIN-$Fase.txt"
