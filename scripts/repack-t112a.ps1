# T1.12a: llama-bench con el repack encendido y apagado, 3 pares intercalados (on/off, off/on, on/off).
# Corre en MELINA, sin nada mas en paralelo. Cada corrida escribe su JSON crudo en el momento.
param([string]$Nodo = 'C:\Users\dei\dei-nodo', [string]$Salida = 'C:\Users\dei\dei-nodo\t112a-repack')
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force $Salida | Out-Null
$bench = Join-Path $Nodo 'bin\llama-bench.exe'
foreach ($modelo in 'Qwen3-30B-A3B-Q6_K', 'Qwen3-30B-A3B-Q4_K_M') {
    $orden = @(1, 0, 0, 1, 1, 0)
    for ($i = 0; $i -lt $orden.Count; $i++) {
        $rep = $orden[$i]
        $par = [int][math]::Floor($i / 2) + 1
        $base = Join-Path $Salida "$modelo-repack$rep-p$par"
        & $bench -m (Join-Path $Nodo "$modelo.gguf") -p 64 -n 128 -t 6 -r 1 --repack $rep -o json > "$base.json" 2> "$base.err"
        "$(Get-Date -Format s) $modelo repack=$rep par=$par fin" | Add-Content (Join-Path $Salida 'progreso.log')
    }
}
'FIN' | Add-Content (Join-Path $Salida 'progreso.log')
