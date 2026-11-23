# T0.8e: muestreador de disco (C: y D: por separado) + RAM disponible a 1 s, con marcas de fase de llama-bench.
# Uso: powershell -ExecutionPolicy Bypass -File scripts/medir-t08e.ps1 -Modo prueba|carga|qwen [-Model D:/...gguf] [-Tag hdd]
# Solo ASCII a proposito (PowerShell 5.1); los nombres de contador en espanol se arman con [char]0xED.
# Las filas de llama-bench salen por stderr en jsonl (-oe jsonl) apenas termina cada test: eso marca el fin de pp y de tg.
param([ValidateSet("prueba", "carga", "qwen")][string]$Modo = "prueba", [string]$Model = "D:/dev/modelos/Qwen3-30B-A3B-Q4_K_M.gguf",
      [string]$Tag = "hdd", [int]$MaxSeg = 0, [string]$Out = "D:/dev/dei/resultados")
$ErrorActionPreference = "Stop"
$bin = "D:/dev/llama-rpc/bin/llama-bench.exe"
$olmoe = "D:/dev/modelos/OLMoE-1B-7B-0924-Q4_K_M.gguf"
New-Item -ItemType Directory -Force $Out | Out-Null
$disco = "Disco f$([char]0xED)sico"
$cnt = @("\$disco(0 C:)\Bytes de lectura de disco/s", "\$disco(1 D:)\Bytes de lectura de disco/s", "\Memoria\Mbytes disponibles")

# Mapea cada muestra por nombre (no por orden): Get-Counter no garantiza el orden pedido.
function Get-Muestra {
    $s = (Get-Counter $cnt -SampleInterval 1).CounterSamples
    $v = { param($p) [int64](($s | Where-Object { $_.Path -like $p }).CookedValue) }
    [pscustomobject]@{ t = (Get-Date).ToString("o"); read_c = (& $v "*(0 c:)*lectura*"); read_d = (& $v "*(1 d:)*lectura*"); avail_mb = (& $v "*mbytes disponibles*") }
}

function Invoke-Bench([string]$model, [string]$tag, [string[]]$extra, [int]$maxSeg) {
    $o = "$Out/t08e-$tag.json"; $e = "$Out/t08e-$tag.err"
    $a = @("-m", $model, "-t", "4", "-o", "json", "-oe", "jsonl") + $extra
    $t0 = Get-Date
    $p = Start-Process $bin -ArgumentList $a -PassThru -NoNewWindow -RedirectStandardOutput $o -RedirectStandardError $e
    $csv = "$Out/t08e-$tag-disco.csv"
    Remove-Item $csv -ErrorAction SilentlyContinue
    while (-not $p.HasExited) {
        $m = Get-Muestra
        $filas = @(Get-Content $e -ErrorAction SilentlyContinue | Where-Object { $_ -like '{*' }).Count
        $m | Add-Member filas_stderr $filas
        # Una linea por muestra, al momento: si el proceso muere, el CSV queda con lo medido hasta ahi.
        $m | Export-Csv $csv -NoTypeInformation -Append
        if ($maxSeg -gt 0 -and ((Get-Date) - $t0).TotalSeconds -ge $maxSeg) { Stop-Process $p -Force; $p.WaitForExit(); break }
    }
    if (Test-Path $csv) { Import-Csv $csv | ForEach-Object { $_.read_c = [int64]$_.read_c; $_.read_d = [int64]$_.read_d; $_.avail_mb = [int64]$_.avail_mb; $_ } }
}

function Show-Resumen($rows) {
    "muestras: $($rows.Count)"
    "read_c MB/s: max {0:N1}, suma GB {1:N3}" -f (($rows | Measure-Object read_c -Maximum).Maximum / 1e6), (($rows | Measure-Object read_c -Sum).Sum / 1e9)
    "read_d MB/s: max {0:N1}, suma GB {1:N3}" -f (($rows | Measure-Object read_d -Maximum).Maximum / 1e6), (($rows | Measure-Object read_d -Sum).Sum / 1e9)
    "avail_mb: min {0}, max {1}" -f ($rows | Measure-Object avail_mb -Minimum).Minimum, ($rows | Measure-Object avail_mb -Maximum).Maximum
}

if ($Modo -eq "prueba") { Show-Resumen (Invoke-Bench $Model "prueba" @("-p", "0", "-n", "4") 10); return }

if ($Modo -eq "carga") {
    $n = [Environment]::ProcessorCount
    $c1 = (Get-CimInstance Win32_PerfFormattedData_PerfOS_Processor -Filter "Name='_Total'").PercentProcessorTime
    Start-Sleep 3
    $c2 = (Get-CimInstance Win32_PerfFormattedData_PerfOS_Processor -Filter "Name='_Total'").PercentProcessorTime
    "CPU total: $c1 % / $c2 %"
    & "$PSScriptRoot/cpu-top.ps1"
    "RAM libre (MB): $([math]::Round((Get-CimInstance Win32_OperatingSystem).FreePhysicalMemory / 1024))"
    Show-Resumen (Invoke-Bench $olmoe "olmoe" @("-p", "64", "-n", "32", "-r", "5") 0)
    return
}

"RAM libre al empezar (MB): $([math]::Round((Get-CimInstance Win32_OperatingSystem).FreePhysicalMemory / 1024))"
Show-Resumen (Invoke-Bench $Model "qwen-$Tag" @("-p", "64", "-n", "32", "-r", "5") 0)
