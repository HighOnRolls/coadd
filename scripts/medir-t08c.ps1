# T0.8c: carga de la PC, control OLMoE, corrida en frio y medida de Qwen3-30B-A3B con muestreo de disco.
# Uso: powershell -File scripts/medir-t08c.ps1 [-N 32] [-R 5]
# Contadores con nombres en espanol (Windows es-AR).
param([int]$N = 32, [int]$R = 5, [switch]$SoloTg, [string]$Out = "D:/dev/dei/resultados")
$bin = "D:/dev/llama-rpc/bin/llama-bench.exe"
$qwen = "D:/dev/modelos/Qwen3-30B-A3B-Q4_K_M.gguf"
$olmoe = "D:/dev/modelos/OLMoE-1B-7B-0924-Q4_K_M.gguf"
New-Item -ItemType Directory -Force $Out | Out-Null

function Get-FreeMB { [math]::Round((Get-CimInstance Win32_OperatingSystem).FreePhysicalMemory / 1024) }

function Invoke-Bench([string]$model, [string]$tag, [string[]]$extra, [bool]$sample) {
    $json = "$Out/t08c-$tag.json"
    $args = @("-m", $model, "-t", "4", "-o", "json") + $extra
    $p = Start-Process $bin -ArgumentList $args -PassThru -NoNewWindow -RedirectStandardOutput $json -RedirectStandardError "$Out/t08c-$tag.err"
    $rows = @()
    if ($sample) {
        while (-not $p.HasExited) {
            $s = Get-Counter '\Disco físico(_Total)\Bytes de lectura de disco/s', '\Memoria\Mbytes disponibles' -SampleInterval 1
            $d = $s.CounterSamples | Where-Object { $_.Path -like '*lectura de disco*' }
            $m = $s.CounterSamples | Where-Object { $_.Path -like '*mbytes disponibles*' }
            $rows += [pscustomobject]@{ t = (Get-Date).ToString("o"); read_bytes_s = [int64]$d.CookedValue; avail_mb = [int64]$m.CookedValue }
        }
        $rows | Export-Csv "$Out/t08c-$tag-disco.csv" -NoTypeInformation
    } else { $p.WaitForExit() }
    [pscustomobject]@{ tag = $tag; free_mb_before = $null; json = $json; disk_gb = if ($rows) { [math]::Round(($rows | Measure-Object read_bytes_s -Sum).Sum / 1e9, 2) } else { $null } }
}

if ($SoloTg) { "== Qwen tg-solo (rerun)"; Invoke-Bench $qwen "qwen-tg" @("-p", "0", "-n", "$N", "-r", "3") $true; return }

# 5. carga de la PC: dos muestras separadas 3 s
$c1 = (Get-CimInstance Win32_PerfFormattedData_PerfOS_Processor -Filter "Name='_Total'").PercentProcessorTime
Start-Sleep 3
$c2 = (Get-CimInstance Win32_PerfFormattedData_PerfOS_Processor -Filter "Name='_Total'").PercentProcessorTime
$a = Get-Process | Select-Object Id, Name, CPU; Start-Sleep 3; $b = Get-Process | Select-Object Id, Name, CPU
$top = $b | ForEach-Object { $x = $_; $q = $a | Where-Object Id -eq $x.Id; if ($q -and $null -ne $x.CPU) { "{0}={1}%" -f $x.Name, [math]::Round(($x.CPU - $q.CPU) / 3 / 4 * 100, 1) } } | Sort-Object { [double](($_ -split '=')[1].TrimEnd('%')) } -Descending | Select-Object -First 5
"CPU total: $c1 % / $c2 %"; "Top: $($top -join ', ')"
"RAM libre antes (MB): $(Get-FreeMB)"
@{ cpu_pct = @($c1, $c2); top = @($top); free_mb_before = Get-FreeMB } | ConvertTo-Json | Set-Content "$Out/t08c-carga.json"

# 6. control OLMoE
"== control OLMoE"; Invoke-Bench $olmoe "olmoe" @("-p", "64", "-n", "32", "-r", "5") $false | Out-Null

# 7. Qwen: frio (descartado) y medida
"== Qwen frio"; "RAM libre (MB): $(Get-FreeMB)"
Invoke-Bench $qwen "qwen-frio" @("-p", "64", "-n", "$N", "-r", "1") $false | Out-Null
$frio = Get-Content "$Out/t08c-qwen-frio.json" -Raw | ConvertFrom-Json
$tgFrio = ($frio | Where-Object { $_.n_gen -gt 0 }).avg_ts
"tg frio: $tgFrio tok/s"
if ($tgFrio -lt 0.2) { $N = 16; $R = 3; "tg frio < 0.2 -> -n 16 -r 3 (marcado)" }
"== Qwen medida (n=$N r=$R)"; "RAM libre (MB): $(Get-FreeMB)"
Invoke-Bench $qwen "qwen" @("-p", "64", "-n", "$N", "-r", "$R") $true
"== Qwen tg-solo con muestreo (para GB/token sin pp)"
Invoke-Bench $qwen "qwen-tg" @("-p", "0", "-n", "$N", "-r", "3") $true
