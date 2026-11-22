# Prueba de reparto por capas con el RPC de llama.cpp (T0.7), lado de la PC principal.
# Uso:
#   .\scripts\prueba-rpc.ps1 -Remota 192.168.1.166 -Puerto 50052
#   .\scripts\prueba-rpc.ps1 -Remota 192.168.1.166 -SoloPing -Condicion actual      # solo latencia
#   .\scripts\prueba-rpc.ps1 -EstadisticasDe ping-melina-actual.txt                  # estadisticas de un ping.exe pegado
# Requiere el rpc-server de MELINA ya arrancado (scripts\nodo-rpc.ps1) para las configuraciones B y C.
# Solo ASCII a proposito (PowerShell 5.1 sin BOM).
param(
    [string]$Remota = '192.168.1.166',
    [int]$Puerto = 50052,
    [int]$Hilos = 4,
    [int]$Repeticiones = 5,
    [int]$Pings = 100,
    [string]$Bin = 'D:\dev\llama-rpc\bin',
    [string]$Modelo = 'D:\dev\modelos\OLMoE-1B-7B-0924-Q4_K_M.gguf',
    [string]$Salida = 'D:\dev\llama-rpc\resultados',
    # -ngl de B. Medido: -ngl 8 deja 7 capas repetitivas + salida en la remota y 9 en la local;
    # -ngl 9 deja las capas 8..15 + salida en la remota y 0..7 en la local (mitad y mitad).
    [int]$CapasRemotasB = 9,
    [string[]]$Configs = @('A', 'B', 'C'),
    [string]$Condicion = 'actual',
    [switch]$SoloPing,
    [switch]$SoloGreedy,
    [int]$RepeticionesGreedy = 2,
    [string]$EstadisticasDe
)
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force $Salida | Out-Null
$sinBom = New-Object Text.UTF8Encoding $false

function Estadisticas-Ping([string[]]$lineas, [int]$enviados) {
    # Funciona con la salida de ping.exe en espanol o ingles: "tiempo=8ms", "tiempo<1m" (sic), "time=8ms".
    # "<1ms" se cuenta como 1 ms (cota superior).
    $t = @()
    foreach ($l in $lineas) {
        if ($l -match '(?i)(?:tiempo|time)\s*[=<]\s*(\d+)\s*ms?') { $t += [double]$Matches[1] }
    }
    if ($t.Count -eq 0) { return $null }
    $o = $t | Sort-Object
    $n = $o.Count
    $mediana = if ($n % 2) { $o[($n - 1) / 2] } else { ($o[$n / 2 - 1] + $o[$n / 2]) / 2 }
    $p95 = $o[[int][Math]::Round(0.95 * ($n - 1), [MidpointRounding]::AwayFromZero)]
    [pscustomobject]@{
        enviados = $enviados; respuestas = $n; perdidos = $enviados - $n
        min_ms = $o[0]; mediana_ms = $mediana; p95_ms = $p95; max_ms = $o[$n - 1]
        media_ms = [Math]::Round(($t | Measure-Object -Average).Average, 2)
        pct_mayor_50ms = [Math]::Round(100.0 * @($t | Where-Object { $_ -gt 50 }).Count / $n, 1)
    }
}

if ($EstadisticasDe) {
    $lineas = Get-Content -LiteralPath $EstadisticasDe
    $enviados = 100
    if (($lineas -join "`n") -match '(?i)(?:enviados|sent)\s*=\s*(\d+)') { $enviados = [int]$Matches[1] }
    Estadisticas-Ping $lineas $enviados | ConvertTo-Json
    return
}

# --- Generacion greedy en B, repetida, contra la referencia (llama-completion, 64 tokens como la referencia)
if ($SoloGreedy) {
    $ref = Get-Content (Join-Path $PSScriptRoot '..\docs\benchmarks\referencia-greedy.json') -Raw -Encoding UTF8 | ConvertFrom-Json
    $prompt = Join-Path $Salida 'prompt-ref.txt'
    [IO.File]::WriteAllText($prompt, $ref.prompt, (New-Object Text.ASCIIEncoding))
    $textos = @()
    foreach ($k in 1..$RepeticionesGreedy) {
        $sal = Join-Path $Salida "gen-B-$k.txt"
        cmd /c "`"$Bin\llama-completion.exe`" -m `"$Modelo`" -t $Hilos -n $($ref.max_tokens) --temp 0 --top-k 1 -no-cnv -f `"$prompt`" --rpc $($Remota):$Puerto -ngl $CapasRemotasB --no-display-prompt > `"$sal`" 2> `"$Salida\gen-B-$k.log`""
        if ($LASTEXITCODE -ne 0) { throw "llama-completion salio con codigo $LASTEXITCODE" }
        $textos += [IO.File]::ReadAllText($sal, [Text.Encoding]::UTF8).Replace("`r`n", "`n")
    }
    function Primer-Distinto([string]$a, [string]$b) {
        $i = 0; $m = [Math]::Min($a.Length, $b.Length)
        while ($i -lt $m -and $a[$i] -eq $b[$i]) { $i++ }
        if ($i -eq $m -and $a.Length -eq $b.Length) { return -1 } else { return $i }
    }
    $r = $ref.texto.Replace("`r`n", "`n")
    "Corridas identicas entre si: $(@($textos | Select-Object -Unique).Count -eq 1)"
    foreach ($k in 1..$textos.Count) {
        $d = Primer-Distinto $textos[$k - 1].Substring(0, [Math]::Min($r.Length, $textos[$k - 1].Length)) $r
        "Corrida $($k): primer caracter distinto de la referencia = $d (-1 = ninguno)"
    }
    return
}

# --- 1. Latencia principal -> remota
$crudo = ping.exe -n $Pings $Remota
[IO.File]::WriteAllLines((Join-Path $Salida "ping-principal-$Condicion.txt"), $crudo, $sinBom)
$estPing = Estadisticas-Ping $crudo $Pings
"Ping principal -> $Remota ($Condicion):"
$estPing | Format-List | Out-String | Write-Host
if ($SoloPing) { return }

# --- 2. Mediciones
function Muestrear-Ram([string]$archivo) {
    # Muestrea la RAM usada del sistema cada segundo, en un trabajo aparte. Se detiene con Stop-Job.
    Start-Job -ArgumentList $archivo -ScriptBlock {
        param($a)
        while ($true) {
            $os = Get-CimInstance Win32_OperatingSystem
            $usadoMb = [Math]::Round(($os.TotalVisibleMemorySize - $os.FreePhysicalMemory) / 1024, 1)
            "$((Get-Date).ToString('o')),$usadoMb" | Add-Content -Path $a
            Start-Sleep -Seconds 1
        }
    }
}

function Medir-Config([string]$nombre, [string[]]$extra) {
    $json = Join-Path $Salida "$nombre.json"
    $log = Join-Path $Salida "$nombre.log"
    $ram = Join-Path $Salida "$nombre-ram-principal.csv"
    Remove-Item $ram -ErrorAction SilentlyContinue
    $args = @('-m', $Modelo, '-t', $Hilos, '-p', 512, '-n', 128, '-r', $Repeticiones, '-o', 'json') + $extra
    $comando = "llama-bench $($args -join ' ')"
    $inicio = Get-Date
    $job = Muestrear-Ram $ram
    Start-Sleep -Seconds 2   # linea base de RAM antes de cargar
    # cmd /c junta stdout y stderr sin que PowerShell 5.1 convierta stderr en errores.
    cmd /c "`"$Bin\llama-bench.exe`" $($args -join ' ') 2> `"$log`"" | Set-Content -Path $json -Encoding ascii
    $codigo = $LASTEXITCODE
    $fin = Get-Date
    Stop-Job $job; Remove-Job $job
    if ($codigo -ne 0) { throw "llama-bench de $nombre salio con codigo $codigo; ver $log" }
    $filas = Get-Content $json -Raw | ConvertFrom-Json
    $mb = Get-Content $ram | ForEach-Object { [double]($_ -split ',')[1] }
    [pscustomobject]@{
        config = $nombre; comando = $comando; inicio = $inicio.ToString('o'); fin = $fin.ToString('o')
        pp512_ts = ($filas | Where-Object { $_.n_prompt -eq 512 }).avg_ts
        pp512_desvio = ($filas | Where-Object { $_.n_prompt -eq 512 }).stddev_ts
        tg128_ts = ($filas | Where-Object { $_.n_gen -eq 128 }).avg_ts
        tg128_desvio = ($filas | Where-Object { $_.n_gen -eq 128 }).stddev_ts
        ram_sistema_base_mb = ($mb | Select-Object -First 1)
        ram_sistema_pico_mb = ($mb | Measure-Object -Maximum).Maximum
    }
}

$rpc = "$($Remota):$Puerto"
$definiciones = [ordered]@{
    A = @('-ngl', '0')
    B = @('--rpc', $rpc, '-ngl', $CapasRemotasB)
    C = @('--rpc', $rpc, '-ngl', '99')
}
$resultados = @()
foreach ($c in $Configs) {
    if (-not $definiciones.Contains($c)) { throw "Config desconocida: $c" }
    "== Config $c =="
    $r = Medir-Config $c $definiciones[$c]
    $r | Format-List | Out-String | Write-Host
    $resultados += $r
}

$resumen = [pscustomobject]@{
    equipo = $env:COMPUTERNAME; remota = $rpc; hilos_locales = $Hilos; repeticiones = $Repeticiones
    condicion_ping = $Condicion; ping_principal = $estPing; configs = $resultados
}
$destino = Join-Path $Salida "resumen-$Condicion.json"
[IO.File]::WriteAllText($destino, ($resumen | ConvertTo-Json -Depth 6), $sinBom)
"Resumen en $destino"
