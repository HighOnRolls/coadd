# Genera docs/benchmarks/rpc-<equipo>.json y .md de T0.7 a partir de los crudos de docs/benchmarks/crudos-rpc/.
# Ninguna cifra se tipea a mano: todo sale de los archivos (estadísticas de ping, costos de red, greedy, RAM, trazas).
#   .\scripts\informe-rpc.ps1
# Lo que no sale de un archivo (RAM de B y C en la condición (a), perdida) va marcado como tal en el texto.
# Este archivo lleva BOM a propósito: PowerShell 5.1 lee mal un .ps1 con tildes si no lo tiene.
# El .md y el .json se escriben en UTF-8 sin BOM.
param(
    [string]$Equipo = 'DESKTOP-3HOB43F',
    [string]$Raiz = (Split-Path $PSScriptRoot -Parent)
)
$ErrorActionPreference = 'Stop'
$bm = Join-Path $Raiz 'docs\benchmarks'
$cr = Join-Path $bm 'crudos-rpc'
$es = [Globalization.CultureInfo]::GetCultureInfo('es-AR')
$inv = [Globalization.CultureInfo]::InvariantCulture
function F($x, [int]$d = 1) { if ($null -eq $x) { return '-' }; ([double]$x).ToString("F$d", $es) }
function J($f) { Get-Content (Join-Path $cr $f) -Raw -Encoding UTF8 | ConvertFrom-Json }

# ---------- estadísticas de ping (p95 = valor ordenado en la posición round(0,95*(n-1)), como en los scripts)
function Estad-Ping([double[]]$t, [int]$enviados) {
    $o = $t | Sort-Object; $n = $o.Count
    $med = if ($n % 2) { $o[($n - 1) / 2] } else { ($o[$n / 2 - 1] + $o[$n / 2]) / 2 }
    [pscustomobject]@{
        enviados = $enviados; respuestas = $n; perdidos = $enviados - $n; min_ms = $o[0]; mediana_ms = $med
        p95_ms = $o[[int][Math]::Round(0.95 * ($n - 1), [MidpointRounding]::AwayFromZero)]; max_ms = $o[$n - 1]
        media_ms = [Math]::Round(($t | Measure-Object -Average).Average, 2)
        pct_mayor_50ms = [Math]::Round(100.0 * @($t | Where-Object { $_ -gt 50 }).Count / $n, 1)
    }
}
function Ping-Txt([string]$f) {
    $l = @(Get-Content (Join-Path $cr $f))   # Get-Content detecta UTF-8 con BOM y UTF-16
    $t = @(); foreach ($x in $l) { if ($x -match '(?i)tiempo\s*[=<]\s*(\d+)\s*ms?') { $t += [double]$Matches[1] } elseif ($x -match '^Success (\d+)$') { $t += [double]$Matches[1] } }
    $env = $t.Count; foreach ($x in $l) { if ($x -match '(?i)enviados\s*=\s*(\d+)') { $env = [int]$Matches[1] } }
    Estad-Ping $t $env
}
function Ping-Json([string]$f) { $j = J $f; Estad-Ping @($j.muestras_ms | ForEach-Object { [double]$_ }) ([int]$j.enviados) }

$ping = [ordered]@{
    principal_a_melina = [ordered]@{
        a_frio = Ping-Txt 'principal-ping-frio-a.txt'; a_caliente = Ping-Json 'principal-ping-caliente-a.json'
        b_frio = Ping-Txt 'principal-ping-frio-b.txt'; b_caliente = Ping-Json 'principal-ping-caliente-b.json' }
    melina_a_principal = [ordered]@{
        a_frio = Ping-Txt 'melina-ping-frio-a.txt'; a_caliente = Ping-Txt 'melina-ping-caliente-a.txt'
        b_frio = Ping-Txt 'melina-ping-frio-b.txt'; b_caliente = Ping-Txt 'melina-ping-caliente-b.txt' }
}

# ---------- rendimiento
$ra = J 'principal-resumen-a.json'; $rb = J 'principal-resumen-b.json'
$cA = $ra.configs | Where-Object config -eq 'A'; $cBa = $ra.configs | Where-Object config -eq 'B'; $cC = $ra.configs | Where-Object config -eq 'C'; $cBb = $rb.configs[0]
$pcpu = (J 'principal-A.json')[0].cpu_info; $D = J 'melina-D.json'; $dpp = $D | Where-Object n_prompt -eq 512; $dtg = $D | Where-Object n_gen -eq 128
function Conf($c, $nombre, $cond, $comando, $ram) { [pscustomobject]@{ config = $nombre; condicion_wifi = $cond; comando = $comando; pp512_ts = $c[0]; pp512_desvio = $c[1]; tg128_ts = $c[2]; tg128_desvio = $c[3]; ram = $ram } }
$res = [ordered]@{
    A = Conf @($cA.pp512_ts, $cA.pp512_desvio, $cA.tg128_ts, $cA.tg128_desvio) 'A' 'n/a' $cA.comando ([pscustomobject]@{ sistema_principal_base_mb = $cA.ram_sistema_base_mb; sistema_principal_pico_mb = $cA.ram_sistema_pico_mb })
    B_a = Conf @($cBa.pp512_ts, $cBa.pp512_desvio, $cBa.tg128_ts, $cBa.tg128_desvio) 'B' 'a' $cBa.comando ([pscustomobject]@{ sistema_principal_base_mb = $cBa.ram_sistema_base_mb; sistema_principal_pico_mb = $cBa.ram_sistema_pico_mb })
    B_b = Conf @($cBb.pp512_ts, $cBb.pp512_desvio, $cBb.tg128_ts, $cBb.tg128_desvio) 'B' 'b' $cBb.comando ([pscustomobject]@{ sistema_principal_base_mb = $cBb.ram_sistema_base_mb; sistema_principal_pico_mb = $cBb.ram_sistema_pico_mb })
    C = Conf @($cC.pp512_ts, $cC.pp512_desvio, $cC.tg128_ts, $cC.tg128_desvio) 'C' 'a' $cC.comando ([pscustomobject]@{ sistema_principal_base_mb = $cC.ram_sistema_base_mb; sistema_principal_pico_mb = $cC.ram_sistema_pico_mb })
    D = Conf @($dpp.avg_ts, $dpp.stddev_ts, $dtg.avg_ts, $dtg.stddev_ts) 'D' 'n/a' 'llama-bench.exe -v -m C:\dei-nodo\OLMoE-1B-7B-0924-Q4_K_M.gguf -t 6 -p 512 -n 128 -r 5 -o json -ngl 0 (en MELINA, rpc-server apagado)' $null
}

# ---------- fuente de cada fila: el crudo de llama-bench (si existe y coincide con el resumen del script) o solo el resumen
function Igual($archivo, $x) {
    $p = Join-Path $cr $archivo; if (-not (Test-Path $p)) { return $false }
    $raw = J $archivo; $pp = ($raw | Where-Object n_prompt -eq 512).avg_ts; $tg = ($raw | Where-Object n_gen -eq 128).avg_ts
    ([Math]::Abs($pp - $x.pp512_ts) -lt 1e-9) -and ([Math]::Abs($tg - $x.tg128_ts) -lt 1e-9)
}
$fuente = [ordered]@{
    A = $(if (Igual 'principal-A.json' $res.A) { 'crudo `principal-A.json` (coincide con el resumen del script)' } else { 'resumen del script' })
    B_a = $(if (Igual 'principal-B-a.json' $res.B_a) { 'crudo' } else { 'resumen del script (`principal-resumen-a.json`); crudo perdido (ver errores-T0.7.md, punto 2)' })
    B_b = $(if (Igual 'principal-B-b.json' $res.B_b) { 'crudo `principal-B-b.json` (coincide con el resumen del script)' } else { 'resumen del script' })
    C = $(if (Igual 'principal-C.json' $res.C) { 'crudo `principal-C.json` (coincide con el resumen del script)' } else { 'resumen del script' })
    D = 'crudo `melina-D.json`'
}
foreach ($k in $res.Keys) { $res[$k] | Add-Member -NotePropertyName fuente -NotePropertyValue $fuente[$k] }
# ---------- RAM de MELINA con código: nodo en (b) durante B(b); D desde ram-D.csv
$ramNodo = Import-Csv (Join-Path $cr 'melina-ram-nodo-b.csv') -Header t, usado_mb, rpc_mb
$ini = [datetimeoffset]$cBb.inicio; $fin = [datetimeoffset]$cBb.fin
$sel = @($ramNodo | Where-Object { $t = [datetimeoffset]$_.t; $t -ge $ini -and $t -le $fin })
$ramB = [pscustomobject]@{
    muestras = $sel.Count
    sistema_min_mb = ($sel.usado_mb | ForEach-Object { [double]$_ } | Measure-Object -Minimum).Minimum
    sistema_max_mb = ($sel.usado_mb | ForEach-Object { [double]$_ } | Measure-Object -Maximum).Maximum
    rpc_server_max_mb = ($sel.rpc_mb | ForEach-Object { [double]$_ } | Measure-Object -Maximum).Maximum
    archivo_cubre_desde = $ramNodo[0].t; archivo_cubre_hasta = $ramNodo[-1].t
}
$mD = Import-Csv (Join-Path $cr 'melina-ram-D.csv') -Header t, usado_mb, paginas_s, salida_s
$cargaMs = [double]::Parse(([regex]::Match((Get-Content (Join-Path $cr 'melina-D-log-extracto.txt') -Raw), 'load time\s*=\s*([\d.]+)\s*ms')).Groups[1].Value, $inv)
$t0 = ([datetimeoffset]$mD[0].t).AddSeconds(2); $t1 = [datetimeoffset]$mD[-1].t; $finCarga = $t0.AddMilliseconds($cargaMs); $mitad = $finCarga.AddSeconds(($t1 - $finCarga).TotalSeconds / 2)
function Fase($nombre, [scriptblock]$cond) {
    $s = @($mD | Where-Object { & $cond ([datetimeoffset]$_.t) }); $p = @($s | ForEach-Object { [double]$_.paginas_s }); $o = @($s | ForEach-Object { [double]$_.salida_s })
    [pscustomobject]@{ fase = $nombre; muestras = $s.Count; paginas_s_max = ($p | Measure-Object -Maximum).Maximum; paginas_s_media = [Math]::Round(($p | Measure-Object -Average).Average, 1)
        escritas_pagefile_s_max = ($o | Measure-Object -Maximum).Maximum; ram_usada_max_mb = ($s.usado_mb | ForEach-Object { [double]$_ } | Measure-Object -Maximum).Maximum }
}
$ramD = [pscustomobject]@{
    nota = 'Las fases se estiman: inicio de D = primera fila + 2 s (el script espera 2 s antes de lanzar llama-bench); fin de carga = inicio + "load time" de D.log.'
    load_time_ms = $cargaMs
    ram_usada_min_mb = ($mD.usado_mb | ForEach-Object { [double]$_ } | Measure-Object -Minimum).Minimum; ram_usada_max_mb = ($mD.usado_mb | ForEach-Object { [double]$_ } | Measure-Object -Maximum).Maximum
    fases = @((Fase 'carga' { param($x) $x -le $finCarga }), (Fase 'medición' { param($x) $x -gt $finCarga }), (Fase 'medición (mitad final)' { param($x) $x -gt $mitad }))
}

# ---------- reparto de capas observado (logs de llama-bench -v)
$capasTxt = @(Get-Content (Join-Path $cr 'principal-reparto-capas.txt'))
function Reparto($marca) {
    $bloque = @(); $dentro = $false
    foreach ($l in $capasTxt) { if ($l -like '== capas-*') { $dentro = ($l -like "*config $marca*"); continue }; if ($dentro) { $bloque += $l } }
    $asig = @{}; foreach ($l in $bloque) { if ($l -match 'layer +(\d+) assigned to device (\S+?),?\s') { $d = $Matches[2].TrimEnd(','); if (-not $asig.ContainsKey($d)) { $asig[$d] = @() }; $asig[$d] += [int]$Matches[1] } }
    $buf = @(); foreach ($l in $bloque) { if ($l -match 'load_tensors:\s+(\S+)\s+model buffer size =\s+([\d.]+) MiB') { $buf += [pscustomobject]@{ buffer = $Matches[1]; mib = [double]::Parse($Matches[2], $inv) } } }
    $off = ($bloque | Where-Object { $_ -match 'offloaded \d+/\d+ layers' } | Select-Object -First 1)
    [pscustomobject]@{ config = $marca; capas_por_dispositivo = @($asig.Keys | Sort-Object | ForEach-Object { [pscustomobject]@{ dispositivo = $_; capas = @($asig[$_] | Sort-Object) } }); buffers = $buf; linea_offloaded = [string]$off }
}
$reparto = @((Reparto 'B'), (Reparto 'C'))

# ---------- greedy contra la referencia
$ref = (Get-Content (Join-Path $bm 'referencia-greedy.json') -Raw -Encoding UTF8 | ConvertFrom-Json)
$rt = $ref.texto.Replace("`r`n", "`n")
function Gen($f) { [IO.File]::ReadAllText((Join-Path $cr $f), [Text.Encoding]::UTF8).Replace("`r`n", "`n") }
function PrimerDist([string]$a, [string]$b) { $m = [Math]::Min($a.Length, $b.Length); $i = 0; while ($i -lt $m -and $a[$i] -eq $b[$i]) { $i++ }; if ($i -eq $m) { -1 } else { $i } }
$gens = [ordered]@{ A = 'principal-gen-A.txt'; B_0 = 'principal-gen-B-0.txt'; B_1 = 'principal-gen-B-1.txt'; B_2 = 'principal-gen-B-2.txt'; C = 'principal-gen-C.txt' }
$greedy = [ordered]@{ referencia_max_tokens = $ref.max_tokens; referencia_caracteres = $rt.Length; corridas = @() }
$txt = @{}; foreach ($k in $gens.Keys) { $txt[$k] = Gen $gens[$k]; $pd = PrimerDist $txt[$k] $rt
    $greedy.corridas += [pscustomobject]@{ corrida = $k; caracteres = $txt[$k].Length; primer_caracter_distinto = $pd; prefijo_igual_a_la_referencia = ($pd -eq -1) } }
$greedy.corridas_de_B_identicas_entre_si = (($txt['B_0'] -ceq $txt['B_1']) -and ($txt['B_1'] -ceq $txt['B_2']))
$iB = PrimerDist $txt['B_1'] $rt
$greedy.B_alrededor_de_la_diferencia = [pscustomobject]@{ B = $txt['B_1'].Substring([Math]::Max(0, $iB - 3), 12); referencia = $rt.Substring([Math]::Max(0, $iB - 3), 12) }
$greedy.tokens_referencia_primeros_5 = @($ref.tokens | Select-Object -First 5)

# ---------- trazas
$cmp = J 'comparacion-trazas.json'; $det = J 'detalle-diferencias.json'
$tg = [pscustomobject]@{
    prompts = @($cmp | ForEach-Object { [pscustomobject]@{ prompt = $_.prompt; tokens_prompt = $_.tokens_prompt_comparados; tokens_prompt_distintos = $_.tokens_prompt_distintos; primer_token_generado_distinto_k = $_.primer_generado_distinto_idx
        pares_prompt = $_.prompt_pares; prompt_conjunto_distinto = $_.prompt_conjunto_distinto; prompt_solo_orden_distinto = $_.prompt_solo_orden_distinto
        pares_generado_comparados = $_.generado_pares; generado_conjunto_distinto = $_.generado_conjunto_distinto; generado_solo_orden_distinto = $_.generado_solo_orden_distinto
        primer_par_ruteo_distinto = $(if ($null -ne $_.primer_par_ruteo_distinto_capa) { [pscustomobject]@{ fase = $_.primer_par_ruteo_distinto_fase; k = $_.primer_par_ruteo_distinto_k; capa = $_.primer_par_ruteo_distinto_capa } } else { $null })
        pesos_prompt_comparados = $_.prompt_pesos_comparados; pesos_prompt_iguales = $_.prompt_pesos_iguales; peso_prompt_dif_abs_max = $_.prompt_peso_dif_abs_max
        pesos_generado_comparados = $_.generado_pesos_comparados; pesos_generado_iguales = $_.generado_pesos_iguales; peso_generado_dif_abs_max = $_.generado_peso_dif_abs_max } })
    detalle = $det
}
function Coadd($campo) { ($cmp | Measure-Object $campo -Sum).Sum }
$totales = [pscustomobject]@{
    pares_prompt = Coadd 'prompt_pares'; prompt_conjunto_distinto = Coadd 'prompt_conjunto_distinto'; prompt_solo_orden_distinto = Coadd 'prompt_solo_orden_distinto'
    pares_generado = Coadd 'generado_pares'; generado_conjunto_distinto = Coadd 'generado_conjunto_distinto'; generado_solo_orden_distinto = Coadd 'generado_solo_orden_distinto'
    pesos_prompt = Coadd 'prompt_pesos_comparados'; pesos_prompt_iguales = Coadd 'prompt_pesos_iguales'; pesos_generado = Coadd 'generado_pesos_comparados'; pesos_generado_iguales = Coadd 'generado_pesos_iguales'
    tokens_generados_comparados = [int]((Coadd 'generado_pares') / 16) }
$tg | Add-Member -NotePropertyName totales -NotePropertyValue $totales

# ---------- sobrecarga de la traza
$tm = Get-Content (Join-Path $bm 'tiempos-capa-MELINA.json') -Raw -Encoding UTF8 | ConvertFrom-Json
$tp = Get-Content (Join-Path $bm 'tiempos-capa-DESKTOP-3HOB43F.json') -Raw -Encoding UTF8 | ConvertFrom-Json
function Sobre($j) { @($j.sobrecarga | ForEach-Object { [pscustomobject]@{ modo = $_.modo; tg_tps_media = [Math]::Round($_.tg_tps.media, 2); tg_tps_desvio = [Math]::Round($_.tg_tps.desvio, 2); diferencia_pct_contra_sin_traza_mas_es_mas_rapido = [Math]::Round(-1 * $_.caida_pct, 1) } }) }
$sobre = [ordered]@{ MELINA = Sobre $tm; principal = Sobre $tp }

# ---------- estimación (paso 6): costos de red y proyección por expertos. Es ESTIMACIÓN, no medida.
$tA = 1000 / $res.A.tg128_ts; $tBa = 1000 / $res.B_a.tg128_ts; $tBb = 1000 / $res.B_b.tg128_ts; $tC = 1000 / $res.C.tg128_ts; $tD = 1000 / $res.D.tg128_ts
$fA = 8 / 17; $fD = 9 / 17   # capas locales / remotas según el log de B (la salida cuenta como capa remota)
$refB = $tA * $fA + $tD * $fD
$cost = [ordered]@{
    ms_por_token = [ordered]@{ A = $tA; D = $tD; C = $tC; B_a = $tBa; B_b = $tBb }
    fracciones_de_capas_B = [pscustomobject]@{ f_A_local = $fA; f_D_remota = $fD; fuente = 'principal-reparto-capas.txt: 8 entradas en CPU (0-7), 9 en RPC0 (8-16, la 16 es la salida)' }
    costo_red_simple_B_a = $tBa - $tA; costo_red_simple_B_b = $tBb - $tA
    referencia_B_tA_fA_mas_tD_fD = $refB
    costo_red_B_a = $tBa - $refB; costo_red_B_b = $tBb - $refB
    costo_red_C = $tC - $tD
}
$rtt = [ordered]@{ a = [pscustomobject]@{ caliente_mediana = $ping.principal_a_melina.a_caliente.mediana_ms; caliente_p95 = $ping.principal_a_melina.a_caliente.p95_ms; frio_mediana = $ping.principal_a_melina.a_frio.mediana_ms; frio_p95 = $ping.principal_a_melina.a_frio.p95_ms }
                   b = [pscustomobject]@{ caliente_mediana = $ping.principal_a_melina.b_caliente.mediana_ms; caliente_p95 = $ping.principal_a_melina.b_caliente.p95_ms; frio_mediana = $ping.principal_a_melina.b_frio.mediana_ms; frio_p95 = $ping.principal_a_melina.b_frio.p95_ms } }
function Equiv($costo, $r) { [pscustomobject]@{ caliente_mediana = $costo / $r.caliente_mediana; caliente_p95 = $costo / $r.caliente_p95; frio_mediana = $costo / $r.frio_mediana; frio_p95 = $costo / $r.frio_p95 } }
$cost.equivalencia_en_rtt = [ordered]@{ B_a_con_rtt_a = Equiv $cost.costo_red_B_a $rtt.a; B_b_con_rtt_b = Equiv $cost.costo_red_B_b $rtt.b; C_con_rtt_a = Equiv $cost.costo_red_C $rtt.a }
function Proy($r) { $f = { param($x) $m = $tA + 16 * $x; [pscustomobject]@{ rtt_ms = $x; ms_por_token = $m; tok_s = 1000 / $m } }
    [pscustomobject]@{ caliente_mediana = & $f $r.caliente_mediana; caliente_p95 = & $f $r.caliente_p95; frio_mediana = & $f $r.frio_mediana } }
$cost.proyeccion_por_expertos_16_rtt = [ordered]@{ a = Proy $rtt.a; b = Proy $rtt.b; nota = 'ESTIMACIÓN: tiempo de A + 16 x RTT por token, con el RTT principal->MELINA. No es una medida.' }

# ---------- JSON
$datos = [ordered]@{
    tarea = 'T0.7'; equipo = $Equipo; generado_por = 'scripts/informe-rpc.ps1'
    llama_cpp = [pscustomobject]@{ commit = 'd81235049384534c167caea52b85a694f6103d14'; version = '0.6.0-dev (build 1, commit d812350)'; compilador = 'MSVC 19.51.36260.0 x64'; opciones = (Get-Content (Join-Path $cr 'principal-cmake-opciones.txt') -Raw).Trim() }
    ping = $ping; rendimiento = $res; ram_melina_B_b = $ramB; ram_melina_D = $ramD; reparto_de_capas = $reparto; greedy = $greedy; trazas = $tg; sobrecarga_traza = $sobre; estimacion = $cost
}
[IO.File]::WriteAllText((Join-Path $bm "rpc-$Equipo.json"), ($datos | ConvertTo-Json -Depth 12), (New-Object Text.UTF8Encoding $false))

# ---------- Markdown
$L = New-Object System.Collections.Generic.List[string]
function A($s = '') { $L.Add($s) }
function Fila($celdas) { '| ' + ($celdas -join ' | ') + ' |' }
$pp = $ping.principal_a_melina; $pm = $ping.melina_a_principal
function PingFila($nombre, $s) { Fila @($nombre, $s.respuestas, $s.perdidos, (F $s.min_ms 0), (F $s.mediana_ms 1), (F $s.p95_ms 0), (F $s.max_ms 0), (F $s.media_ms 2), ((F $s.pct_mayor_50ms 1) + ' %')) }
$opc = (Get-Content (Join-Path $cr 'principal-cmake-opciones.txt') -Raw).Trim()
A "# T0.7 - Prueba de reparto por capas con el RPC de llama.cpp ($Equipo)"
A; A 'Solo hechos medidos. La interpretación la hace quien lee. Generado por `scripts/informe-rpc.ps1` desde `docs/benchmarks/crudos-rpc/`.'
A; A '## 1. Equipos'
A; A (Fila @('', 'Principal', 'Segunda')); A (Fila @('---', '---', '---'))
A (Fila @('Nombre', 'DESKTOP-3HOB43F', 'MELINA'))
A (Fila @('CPU', ($pcpu.Trim() + ', 4 hilos usados (medido: principal-A.json)'), ($dpp.cpu_info.Trim() + ', 6 hilos usados (medido: `melina-D.json`)')))
A (Fila @('RAM', '16 GB (spec)', '15,4 GB (spec); el nodo informó 15724 MiB totales y 6321 MiB libres al arrancar (dato del usuario)'))
A (Fila @('Red', 'Wi-Fi "NET-72A4" (adaptador "Wi-Fi 3"), 192.168.1.85, enlace de 433,3 Mbps (medido)', 'Wi-Fi, 192.168.1.166 (spec)'))
A (Fila @('Energía', 'Plan "Alto rendimiento"; ahorro de energía del Wi-Fi en corriente = 0 (rendimiento máximo); ambos leídos con `powercfg`', 'Enchufada y plan "Mejor rendimiento" (dicho por el usuario, sin lectura propia)'))
A; A '**Condición de Wi-Fi de MELINA.** (a) = configuración original; el valor de su ahorro de energía **se perdió** (sección 10). (b) = ahorro de energía en 0 (rendimiento máximo) con `nodo-rpc.ps1 -Wifi maximo`. Al terminar, `-Limpiar` lo dejó en 0, sin restaurar el original.'
A; A '## 2. Build y comandos'
A; A '- llama.cpp `d81235049384534c167caea52b85a694f6103d14` (ggml-org/llama.cpp, `llama.cpp : bump version to 0.6.0 (#29997)`), el mismo commit que trae `llama-cpp-sys-2` 0.1.161. Se bajó con `git fetch --depth 1 origin <commit>` porque la fuente publicada en el crate está recortada (faltan `CMakeLists.txt`).'
A '- Compilador: MSVC 19.51.36260.0 x64. Versión informada por el binario: `0.6.0-dev (build 1, commit d812350)`.'
A ('- Opciones de CMake, exactas (`principal-cmake-opciones.txt`): `' + $opc + '`')
A '- Targets compilados: `llama-bench`, `ggml-rpc-server` y `llama-completion`. En este commit no existe `llama-cli` como target (el ejecutable `llama` exige el servidor, desactivado) y `rpc-server` se llama `ggml-rpc-server`. La generación greedy usa `llama-completion`.'
A '- `ggml-rpc-server` tiene caché local de tensores (`-c`) y se usó. Arranque: `ggml-rpc-server.exe -H 192.168.1.166 -p 50052 -t 6 -c`.'
A '- Comandos de `llama-bench` (campo `comando` de cada resumen):'
foreach ($k in 'A', 'B_a', 'B_b', 'C', 'D') { A ('  - ' + $k + ': `' + $res[$k].comando + '`') }
A '- Greedy (64 tokens, como la referencia): `llama-completion.exe -m <modelo> -t 4 -n 64 --temp 0 --top-k 1 -no-cnv -f prompt-ref.txt --rpc 192.168.1.166:50052 -ngl 9 --no-display-prompt` (B). A usa `-ngl 0` sin `--rpc`; C usa `-ngl 99`.'
A '- `dei trazar` en MELINA: `dei.exe trazar C:\dei-nodo\OLMoE-1B-7B-0924-Q4_K_M.gguf --prompts C:\dei-nodo\prompts-ruteo.json --salida C:\dei-nodo\trazas --docs C:\dei-nodo\docs --hilos 6`.'
A; A '## 3. Red: ping'
A; A 'p95 = valor ordenado en la posición round(0,95·(n−1)). "Caliente" = 200 pings seguidos sin pausa (`System.Net.NetworkInformation.Ping`); "frío" = `ping -n 100`. Las respuestas `<1ms` de los ping en frío cuentan 1 ms. Los archivos originales están en `crudos-rpc/`.'
A; A '### Principal → MELINA'
A; A (Fila @('Condición', 'Resp.', 'Perd.', 'Mín', 'Mediana', 'p95', 'Máx', 'Media', '> 50 ms')); A (Fila @('---', '---:', '---:', '---:', '---:', '---:', '---:', '---:', '---:'))
A (PingFila '(a) frío' $pp.a_frio); A (PingFila '(a) caliente' $pp.a_caliente); A (PingFila '(b) frío' $pp.b_frio); A (PingFila '(b) caliente' $pp.b_caliente)
A; A '### MELINA → principal'
A; A (Fila @('Condición', 'Resp.', 'Perd.', 'Mín', 'Mediana', 'p95', 'Máx', 'Media', '> 50 ms')); A (Fila @('---', '---:', '---:', '---:', '---:', '---:', '---:', '---:', '---:'))
A (PingFila '(a) frío' $pm.a_frio); A (PingFila '(a) caliente' $pm.a_caliente); A (PingFila '(b) frío' $pm.b_frio); A (PingFila '(b) caliente' $pm.b_caliente)
A; A 'Notas: el archivo de (a) frío MELINA→principal tiene 100 enviados y 1 perdido. El de (a) caliente MELINA→principal tiene una ráfaga de 15 muestras seguidas con 259, 36, 5, 44, 45, 51, 127, 67, 27, 110, 42, 28, 19, 81 y 22 ms. Los ping calientes de MELINA solo traen líneas `Success N`: el total de enviados se toma igual a las respuestas.'
A; A '## 4. Rendimiento (llama-bench, 5 repeticiones, media ± desvío)'
A; A '4 hilos en la principal, 6 en MELINA. B reparte con `-ngl 9`. B se midió en las dos condiciones de Wi-Fi; C solo en (a).'
A; A (Fila @('Config', 'Wi-Fi', 'pp512 (t/s)', 'tg128 (t/s)', 'ms/token (tg)', 'Fuente')); A (Fila @('---', '---', '---:', '---:', '---:', '---'))
foreach ($k in 'A', 'B_a', 'B_b', 'C', 'D') { $r = $res[$k]; A (Fila @($r.config, $r.condicion_wifi, ((F $r.pp512_ts 1) + ' ± ' + (F $r.pp512_desvio 1)), ((F $r.tg128_ts 2) + ' ± ' + (F $r.tg128_desvio 2)), (F (1000 / $r.tg128_ts) 2), $r.fuente)) }
A; A '- A: solo local con este build. T0.4 (llama-cpp-2) dio pp512 85,5 y tg128 24,2.'
A '- C: todo en MELINA vía RPC (todas las capas y la salida). D: `llama-bench` local en MELINA con `rpc-server` apagado y el modelo copiado en `C:\dei-nodo`.'
A '- Una primera corrida de A dio 74,7 y 20,8 con unos 8 GB de RAM ocupados por otras aplicaciones; se descartó y se repitió con el equipo quieto (la de la tabla).'
A; A '### RAM'
A; A (Fila @('Config', 'Sistema de la principal: base → pico (MB)')); A (Fila @('---', '---'))
foreach ($k in 'A', 'B_a', 'B_b', 'C') { $r = $res[$k]; A (Fila @(($r.config + ' (' + $r.condicion_wifi + ')'), ((F $r.ram.sistema_principal_base_mb 1) + ' → ' + (F $r.ram.sistema_principal_pico_mb 1)))) }
A; A ('- MELINA, B en (b), con código sobre `melina-ram-nodo-b.csv` (' + $ramB.muestras + ' muestras entre el inicio y el fin de B): RAM de sistema usada entre ' + (F $ramB.sistema_min_mb 1) + ' y ' + (F $ramB.sistema_max_mb 1) + ' MB; memoria del `rpc-server` hasta ' + (F $ramB.rpc_server_max_mb 1) + ' MB.')
A '- MELINA, B y C en (a): el `ram.csv` de esa sesión **se sobrescribió** al reiniciar el nodo para (b). Solo hay una lectura a ojo del CSV pegado en el chat, sin recálculo: `rpc-server` con pico de unos 2201 MB en B y de unos 4105 MB en C. No está respaldado por un archivo.'
A ('- MELINA, D, con código sobre `melina-ram-D.csv`: RAM usada entre ' + (F $ramD.ram_usada_min_mb 1) + ' y ' + (F $ramD.ram_usada_max_mb 1) + ' MB.')
A; A '### Paginación en D (MELINA)'
A; A ('Tiempo de carga según `D.log`: ' + (F $ramD.load_time_ms 0) + ' ms. ' + $ramD.nota)
A; A (Fila @('Fase', 'Muestras', 'Páginas/s máx', 'Páginas/s media', 'Escritas al pagefile/s máx', 'RAM usada máx (MB)')); A (Fila @('---', '---:', '---:', '---:', '---:', '---:'))
foreach ($f in $ramD.fases) { A (Fila @($f.fase, $f.muestras, (F $f.paginas_s_max 0), (F $f.paginas_s_media 1), (F $f.escritas_pagefile_s_max 0), (F $f.ram_usada_max_mb 1))) }
A; A 'Páginas/s incluye las del mmap del modelo; por eso se registran también las escritas al pagefile, que solo suben con presión de memoria. En la principal, sin presión de memoria, una corrida de prueba dio unas 1052 páginas/s de media en la mitad final y otra 13,9: el valor depende de la caché del archivo.'
A; A '## 5. Reparto de capas observado (logs de `llama-bench -v`)'
foreach ($r in $reparto) {
    A; A ('**Config ' + $r.config + '** - ' + $r.linea_offloaded.Trim())
    foreach ($d in $r.capas_por_dispositivo) { A ('- ' + $d.dispositivo + ': capas ' + ($d.capas -join ', ')) }
    A ('- Buffers: ' + (($r.buffers | ForEach-Object { $_.buffer + ' ' + (F $_.mib 2) + ' MiB' }) -join '; '))
}
A; A 'La capa 16 es la de salida. En B, `-ngl 8` deja 7 capas repetitivas más la salida en MELINA y 9 en la principal; con `-ngl 9` quedan las capas 8 a 15 y la salida en MELINA, y las 0 a 7 en la principal. `MUL_MAT_ID` (operaciones MoE) funciona por RPC en este commit: B y C corren sin errores con los expertos en `RPC0`.'
A; A '## 6. Greedy contra la referencia'
A; A ('Referencia: ' + $greedy.referencia_max_tokens + ' tokens (no 128), ' + $greedy.referencia_caracteres + ' caracteres, hecha con llama-cpp-2 0.1.161 en la principal. Las corridas usan `llama-completion` de este build; la comparación es por texto.')
A; A (Fila @('Corrida', 'Caracteres', 'Primer carácter distinto de la referencia')); A (Fila @('---', '---:', '---:'))
foreach ($c in $greedy.corridas) { A (Fila @($c.corrida, $c.caracteres, $(if ($c.primer_caracter_distinto -eq -1) { 'ninguno (prefijo igual a la referencia)' } else { $c.primer_caracter_distinto }))) }
A; A ('- Las tres corridas de B son idénticas entre sí: ' + $(if ($greedy.corridas_de_B_identicas_entre_si) { 'sí' } else { 'no' }) + '.')
A ('- Alrededor de la diferencia, B: `' + ($greedy.B_alrededor_de_la_diferencia.B -replace "`n", '\n') + '` y referencia: `' + ($greedy.B_alrededor_de_la_diferencia.referencia -replace "`n", '\n') + '`.')
A ('- Los primeros tokens de la referencia son ' + ($greedy.tokens_referencia_primeros_5 -join ', ') + '. Que la diferencia esté en el token de índice 3 es una **inferencia** (":", "\n\n" y dos espacios ocupan los caracteres 0 a 4); no se tokenizó el texto de B.')
A '- La referencia no trae logits: no se puede anotar el margen entre el primero y el segundo en ese token.'
A '- A (solo local) y C (todo en MELINA) reproducen la referencia; solo B, que mezcla las dos CPU capa por capa, difiere.'
A; A '## 7. Trazas de ruteo: MELINA contra la principal'
A; A 'Los seis prompts de `prompts-ruteo.json` (mismo archivo en las dos PC, hash igual) y 128 tokens generados. Las trazas de MELINA llegaron en `resultados-melina.zip` (SHA-256 `b722f022484d4e34fe83a134ad9f9597bf55c939b4b839e70b277d7e40130283`, verificado en la principal). Se compararon con `scripts/comparar-trazas.ps1`. El ruteo de la fase generada solo se compara hasta el primer token generado distinto (después los contextos divergen).'
A; A 'Dos cosas distintas, en columnas distintas: el **primer token generado distinto** (k = índice entre los generados, desde 0) y el **primer par token×capa con conjunto de expertos distinto** (k y capa).'
A; A (Fila @('Prompt', 'Tokens del prompt distintos', 'Primer token generado distinto (k)', 'Primer par con ruteo distinto')); A (Fila @('---', '---:', '---:', '---'))
foreach ($p in $tg.prompts) { A (Fila @($p.prompt, $p.tokens_prompt_distintos, $(if ($null -ne $p.primer_token_generado_distinto_k) { $p.primer_token_generado_distinto_k } else { 'ninguno (128 iguales)' }), $(if ($null -ne $p.primer_par_ruteo_distinto) { 'k=' + $p.primer_par_ruteo_distinto.k + ', capa ' + $p.primer_par_ruteo_distinto.capa + ' (' + $p.primer_par_ruteo_distinto.fase + ')' } else { 'ninguno' }))) }
A; A (Fila @('Prompt', 'Pares del prompt', 'Conjunto distinto', 'Solo orden distinto', 'Pares generados comparados', 'Conjunto distinto', 'Solo orden distinto')); A (Fila @('---', '---:', '---:', '---:', '---:', '---:', '---:'))
foreach ($p in $tg.prompts) { A (Fila @($p.prompt, $p.pares_prompt, $p.prompt_conjunto_distinto, $p.prompt_solo_orden_distinto, $p.pares_generado_comparados, $p.generado_conjunto_distinto, $p.generado_solo_orden_distinto)) }
$tt = $tg.totales
A; A ('- Fase prompt: ' + $tt.pares_prompt + ' pares token×capa, ' + $tt.prompt_conjunto_distinto + ' con conjunto distinto y ' + $tt.prompt_solo_orden_distinto + ' con solo el orden distinto. Pesos: ' + $tt.pesos_prompt_iguales + ' de ' + $tt.pesos_prompt + ' idénticos en los archivos.')
A ('- Fase generada (hasta el primer token distinto): ' + $tt.pares_generado + ' pares (' + $tt.tokens_generados_comparados + ' tokens), ' + $tt.generado_conjunto_distinto + ' con conjunto distinto (' + (F (100.0 * $tt.generado_conjunto_distinto / $tt.pares_generado) 2) + ' %) y ' + $tt.generado_solo_orden_distinto + ' con solo el orden distinto. Pesos idénticos: ' + $tt.pesos_generado_iguales + ' de ' + $tt.pesos_generado + '.')
A ('- Diferencia absoluta máxima de pesos en la fase generada, por prompt (incluye capas posteriores a un cambio de ruteo): ' + (($tg.prompts | ForEach-Object { '`' + $_.prompt + '` ' + (F $_.peso_generado_dif_abs_max 4) }) -join '; ') + '.')
$dt = $det
A; A '### Detalle de los pares con conjunto distinto'
A; A 'Los expertos de las trazas vienen ordenados de mayor a menor peso (verificado en 14 816 filas), así que la posición es el ranking en el top-8. "Sale" = está en la principal y no en MELINA; "entra" = al revés. Con más de un experto distinto se emparejan por orden de peso.'
$pcx = $dt.primera_capa_por_token
$hecho1 = [int]$dt.expertos_distintos_por_par.n1; $hecho2 = [int]$pcx.posicion_en_top8_del_que_sale_en_A.'7'; $hecho2n = [int]$pcx.peso_del_que_sale_en_A.n
A; A '**Tres cifras, como hechos (sin interpretar):**'
A ('- ' + $hecho1 + ' de ' + $dt.pares_con_conjunto_distinto + ' pares con conjunto distinto (' + (F (100.0 * $hecho1 / $dt.pares_con_conjunto_distinto) 1) + ' %) difieren en un solo experto.')
A ('- En la primera capa con diferencia de cada token, el experto que sale era el 8.º del top-8 de la principal (posición 7) en ' + $hecho2 + ' de ' + $hecho2n + ' expertos que salen (' + (F (100.0 * $hecho2 / $hecho2n) 1) + ' %).')
A ('- Mediana de la diferencia absoluta de peso entre el experto que sale y el que entra: ' + (F $pcx.dif_abs_peso_sale_vs_entra.mediana 5) + ' en la primera capa de cada token, y ' + (F $dt.dif_abs_peso_sale_vs_entra.mediana 5) + ' en los ' + $dt.pares_con_conjunto_distinto + ' pares.')A; A ('**Los ' + $dt.pares_con_conjunto_distinto + ' pares** (no son independientes: las capas siguientes de un token con una diferencia reciben un estado ya distinto).')
A; A ('- (a) Expertos distintos por par: 1 → ' + $dt.expertos_distintos_por_par.n1 + '; 2 → ' + $dt.expertos_distintos_por_par.n2 + '; 3 o más → ' + $dt.expertos_distintos_por_par.n3_o_mas + '.')
A ('- (b) Posición en el top-8 de la principal del experto que sale (0 = el de mayor peso): ' + (($dt.posicion_en_top8_del_que_sale_en_A.PSObject.Properties | ForEach-Object { $_.Name + '=' + $_.Value }) -join ', ') + '.')
A ('- (c) Peso del que sale (principal): mediana ' + (F $dt.peso_del_que_sale_en_A.mediana 5) + ', media ' + (F $dt.peso_del_que_sale_en_A.media 5) + ', máximo ' + (F $dt.peso_del_que_sale_en_A.max 5) + '. Peso del que entra (MELINA): mediana ' + (F $dt.peso_del_que_entra_en_B.mediana 5) + ', máximo ' + (F $dt.peso_del_que_entra_en_B.max 5) + '. Diferencia absoluta entre ambos: mediana ' + (F $dt.dif_abs_peso_sale_vs_entra.mediana 5) + ', media ' + (F $dt.dif_abs_peso_sale_vs_entra.media 5) + ', máximo ' + (F $dt.dif_abs_peso_sale_vs_entra.max 5) + '. Peso del que sale sobre el top-1 de la principal: mediana ' + (F $dt.peso_del_que_sale_sobre_el_top1_de_A.mediana 3) + '.')
$pc = $dt.primera_capa_por_token
A; A ('**Solo la primera capa con diferencia de cada token** (sin arrastre): ' + $pc.tokens_con_diferencia + ' tokens de ' + $tt.tokens_generados_comparados + ' generados comparados (' + (F (100.0 * $pc.tokens_con_diferencia / $tt.tokens_generados_comparados) 1) + ' %).')
A ('- Expertos distintos: 1 → ' + $pc.expertos_distintos.n1 + '; 2 → ' + $pc.expertos_distintos.n2 + '; 3 o más → ' + $pc.expertos_distintos.n3_o_mas + '.')
A ('- Posición en el top-8 de la principal del que sale: ' + (($pc.posicion_en_top8_del_que_sale_en_A.PSObject.Properties | ForEach-Object { $_.Name + '=' + $_.Value }) -join ', ') + '.')
A ('- Peso del que sale: mediana ' + (F $pc.peso_del_que_sale_en_A.mediana 5) + ', máximo ' + (F $pc.peso_del_que_sale_en_A.max 5) + '. Diferencia absoluta de peso entre el que sale y el que entra: mediana ' + (F $pc.dif_abs_peso_sale_vs_entra.mediana 5) + ', media ' + (F $pc.dif_abs_peso_sale_vs_entra.media 5) + ', máximo ' + (F $pc.dif_abs_peso_sale_vs_entra.max 5) + '.')
A ('- Capa de la primera diferencia: ' + (($pc.capas | ForEach-Object { 'capa ' + $_.capa + '=' + $_.tokens }) -join ', ') + '.')
A; A '## 8. Sobrecarga de la traza (3 rondas, tokens/s de generación)'
A; A 'Columna "Diferencia contra sin traza (+ = más rápido)". En MELINA, "sin traza" fue el más lento en las 3 rondas (22,5; 21,1 y 23,4, contra al menos 23,1 en los otros modos, según la salida de consola de `dei trazar` que pasó el usuario) y siempre corre primero: probable efecto de calentamiento por el orden, sin conclusión.'
foreach ($e in 'MELINA', 'principal') {
    A; A ('**' + $e + '**'); A; A (Fila @('Modo', 'tg (t/s) media', 'desvío', 'Diferencia contra sin traza (+ = más rápido)')); A (Fila @('---', '---:', '---:', '---:'))
    foreach ($s in $sobre[$e]) { A (Fila @($s.modo, (F $s.tg_tps_media 2), (F $s.tg_tps_desvio 2), ((F $s.diferencia_pct_contra_sin_traza_mas_es_mas_rapido 1) + ' %'))) }
}
A; A '## 9. Estimación (paso 6) - ES ESTIMACIÓN, NO MEDIDA'
A; A 'Fórmulas: costo de red de C = t_C − t_D. Costo de red de B = t_B − (t_A·f_A + t_D·f_D), con f_A = 8/17 y f_D = 9/17 (capas por dispositivo según el log). En B la capa de salida (la 16) está en MELINA, por eso cuenta como remota. Se da también la forma simple 1/tg_B − 1/tg_A. D está medida en MELINA.'
A; A (Fila @('Magnitud', 'ms por token')); A (Fila @('---', '---:'))
A (Fila @('t_A', (F $cost.ms_por_token.A 2))); A (Fila @('t_D', (F $cost.ms_por_token.D 2))); A (Fila @('t_C', (F $cost.ms_por_token.C 2))); A (Fila @('t_B (a)', (F $cost.ms_por_token.B_a 2))); A (Fila @('t_B (b)', (F $cost.ms_por_token.B_b 2)))
A (Fila @('Referencia de B: t_A·f_A + t_D·f_D', (F $cost.referencia_B_tA_fA_mas_tD_fD 2)))
A (Fila @('**Costo de red C**', (F $cost.costo_red_C 2)))
A (Fila @('**Costo de red B (a)** / forma simple', ((F $cost.costo_red_B_a 2) + ' / ' + (F $cost.costo_red_simple_B_a 2))))
A (Fila @('**Costo de red B (b)** / forma simple', ((F $cost.costo_red_B_b 2) + ' / ' + (F $cost.costo_red_simple_B_b 2))))
A; A 'Equivalencia en RTT (principal → MELINA; B(a) y C con los RTT de (a), B(b) con los de (b)):'
A; A (Fila @('Caso', 'Costo / RTT caliente mediana', 'Costo / RTT caliente p95', 'Costo / RTT frío mediana', 'Costo / RTT frío p95')); A (Fila @('---', '---:', '---:', '---:', '---:'))
$etq = @{ B_a_con_rtt_a = 'B en (a), RTT de (a)'; B_b_con_rtt_b = 'B en (b), RTT de (b)'; C_con_rtt_a = 'C en (a), RTT de (a)' }
foreach ($k in $cost.equivalencia_en_rtt.Keys) { $e = $cost.equivalencia_en_rtt[$k]; A (Fila @($etq[$k], (F $e.caliente_mediana 2), (F $e.caliente_p95 2), (F $e.frio_mediana 2), (F $e.frio_p95 2))) }
A; A 'Proyección ingenua del reparto por expertos: tiempo de A + 16 × RTT por token.'
A; A (Fila @('Condición', 'RTT usado', 'RTT (ms)', 'ms/token', 'tok/s')); A (Fila @('---', '---', '---:', '---:', '---:'))
foreach ($c in 'a', 'b') { foreach ($q in 'caliente_mediana', 'caliente_p95', 'frio_mediana') { $p = $cost.proyeccion_por_expertos_16_rtt[$c].$q; A (Fila @(('(' + $c + ')'), $q.Replace('_', ' ').Replace('frio', 'frío'), (F $p.rtt_ms 1), (F $p.ms_por_token 1), (F $p.tok_s 2))) } }
A; A '## 10. Limitaciones y datos perdidos'
A; A '- `ram.csv` de MELINA para B y C en (a): se sobrescribió al reiniciar el nodo para (b) (el script borra `ram.csv` al arrancar). Solo existe la lectura a ojo del chat.'
A '- `estado.json` de MELINA: una corrida de `-BenchLocal` con una copia vieja del script ejecutó el arranque completo y dejó `suspension_ac_s=0` y `wifi_ahorro_ac=0`, que ya eran los valores modificados. La suspensión original se repuso a mano (3600 s, dato del usuario). **El valor original del ahorro de energía del Wi-Fi no se conserva en ningún registro**; `-Limpiar` lo dejó en 0 sin restaurar. Se infiere, sin certeza, que no era 0, por la diferencia entre (a) y (b).'
A '- `B.json`, `B.log` y `B-ram-principal.csv` de la corrida B en (a) se sobrescribieron con los de (b) (mismo nombre de archivo para las dos condiciones). Las cifras de B en (a) están en `principal-resumen-a.json`.'
A '- `-Limpiar -BorrarCarpeta` en MELINA borró todo salvo `resultados-melina.zip` (2 128 061 bytes) y no avisó: borraba con `-ErrorAction SilentlyContinue`. La causa concreta no se verificó. Un archivo en uso (el zip recién mandado por mail) es una hipótesis que el script reproduce con un archivo bloqueado a propósito. Ahora avisa y lista lo que no pudo borrar.'
A '- La salida del propio `-Limpiar` en MELINA no se guardó; solo la verificación posterior (sin reglas `DEI-*`, suspensión en corriente 0x00000e10, caché `llama.cpp\rpc` borrada, sin `ggml-rpc-server`).'
A '- La spec v3 no estaba en el disco de la principal; se trabajó con el resumen de sus ajustes (ver `docs/specs/T0.7-prueba-rpc.md`).'
A '- Los `.jsonl` de trazas de MELINA no se commitean (`trazas/` está en `.gitignore`); el SHA-256 del zip que los trajo está en la sección 7.'
A; A '## 11. Archivos'
A; A '- `docs/benchmarks/rpc-DESKTOP-3HOB43F.json`: todas las cifras de este documento.'
A '- `docs/benchmarks/crudos-rpc/`: archivos originales de las dos PC (los de MELINA salen del zip; `melina-ping-frio-b.txt` está en UTF-16, tal como salió de PowerShell 5.1).'
A '- `docs/benchmarks/tiempos-capa-MELINA.json` y `.md`: tiempos por capa de `dei trazar` en MELINA.'
A '- `scripts/prueba-rpc.ps1`, `scripts/nodo-rpc.ps1`, `scripts/ping-caliente.ps1`, `scripts/comparar-trazas.ps1`, `scripts/detalle-diferencias-ruteo.ps1` e `scripts/informe-rpc.ps1`.'
[IO.File]::WriteAllText((Join-Path $bm "rpc-$Equipo.md"), (($L -join "`n") + "`n"), (New-Object Text.UTF8Encoding $false))
"escritos rpc-$Equipo.json y rpc-$Equipo.md ($($L.Count) líneas)"
