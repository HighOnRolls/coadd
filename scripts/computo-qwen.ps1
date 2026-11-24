# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

# T0.8k: computo de Qwen3-30B-A3B del simulador contra lo medido (M1, M9). Sin mediciones nuevas.
# Corre `dei simular grande` con dos TOML (cable con logits 24/24 y Qwen entero en MELINA) y lee
# sus salidas (a una carpeta temporal: no pisa docs/benchmarks/simulacion-grande.*).
# Uso, desde la raiz del repo: powershell -NoProfile -ExecutionPolicy Bypass -File scripts/computo-qwen.ps1

$ErrorActionPreference = 'Stop'
$raiz = Split-Path -Parent $PSScriptRoot
Set-Location $raiz
$cu = [Globalization.CultureInfo]::GetCultureInfo('es-AR')
function F([double]$x, [int]$d = 2) { $x.ToString("F$d", $cu) }
function Leer($ruta) { Get-Content -Raw -Encoding UTF8 (Join-Path $raiz $ruta) | ConvertFrom-Json }

$tmp = Join-Path ([IO.Path]::GetTempPath()) ("computo-qwen-" + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $tmp | Out-Null
function Simular($toml, $nombre) {
    $dir = Join-Path $tmp $nombre
    New-Item -ItemType Directory -Path $dir | Out-Null
    $ErrorActionPreference = 'Continue'   # cargo escribe avisos por stderr
    & cargo run -q -p dei-cli -- simular grande --escenario $toml --docs $dir 2>$null | Out-Null
    $codigo = $LASTEXITCODE
    $ErrorActionPreference = 'Stop'
    if ($codigo -ne 0) { throw "fallo `dei simular grande` con $toml" }
    (Get-Content -Raw -Encoding UTF8 (Join-Path $dir 'simulacion-grande.json') | ConvertFrom-Json)
}
function Cerca($a, $b, $que) { if ([math]::Abs($a - $b) -gt 1e-6 * [math]::Max(1.0, [math]::Abs($b))) { throw "no coincide: $que ($a contra $b)" } }

$cable = Simular 'sim/escenarios/grande-qwen/cable-con-logits.toml' 'cable'
$sola = Simular 'sim/escenarios/grande-qwen/melina-sola.toml' 'melina-sola'
$pc = $cable.prediccion_qwen3_30b
$ps = $sola.prediccion_qwen3_30b
if ($ps.capas_principal -ne 0 -or $ps.capas_melina -ne 48) { throw 'melina-sola.toml no puso las 48 capas en MELINA' }

# --- entradas
$cal = Leer 'sim/calibracion.json'
$ses = Leer 'docs/benchmarks/sesion-DESKTOP-3HOB43F.json'
$dos = Leer 'docs/benchmarks/simulacion-dos-nodos.json'
$qgg = Leer 'sim/modelos/qwen3-30b-a3b-gguf.json'
$ogg = Leer 'sim/modelos/olmoe-gguf.json'
$tomlc = Get-Content -Raw -Encoding UTF8 (Join-Path $raiz 'sim/escenarios/grande-qwen/cable-con-logits.toml')
$inv = [Globalization.CultureInfo]::InvariantCulture
$aMs = [double]::Parse([regex]::Match($tomlc, '(?m)^a_ms\s*=\s*([0-9.]+)').Groups[1].Value, $inv)
$perfil = ($cable.perfiles | Where-Object { $_.perfil.nombre -eq 'Qwen3-30B-A3B' }).perfil
$bwP = [double]$cable.nodos[0].bw_bytes_ms
$bwM = [double]$cable.nodos[1].bw_bytes_ms
$msTgP = [double]$cal.nodos.principal.ms_token_tg.valor
$msTgM = [double]$cal.nodos.melina.ms_token_tg.valor
$kCal = [double]$cal.modelo.expertos_usados.valor
$eCal = [double]$cal.modelo.expertos.valor

# bytes activos por token (misma formula que grande::bytes_activos), por capa y de salida
function BytesCapa($l, $k, $e) { $l.atencion.bytes + $l.router.bytes + $l.fijo.bytes + $k / $e * $l.expertos.bytes }
function BytesActivos($c, $k, $e) { ($c.capas | ForEach-Object { BytesCapa $_ $k $e } | Measure-Object -Sum).Sum + $c.salida.bytes }
$baQ = BytesActivos $qgg.costos $perfil.usados $perfil.expertos
$baO = BytesActivos $ogg.costos $kCal $eCal
# el BW de cada nodo sale de ajustar_nodo: bytes activos de OLMoE / (ms_tg - a_ms)
Cerca $bwP ($baO / ($msTgP - $aMs)) 'bw principal'
Cerca $bwM ($baO / ($msTgM - $aMs)) 'bw melina'

# --- 1. desglose del computo de la prediccion de cable con logits (24/24)
$capP = [int]$pc.capas_principal
$capM = [int]$pc.capas_melina
# El simulador usa los costos del perfil (config.json de HF + bits del GGUF), no los por-capa del
# GGUF: salida = vocab x hidden x bits.resto / 8 (perfil.rs, costos_con_bits, tied = false) y las
# 48 capas son iguales. Los bytes activos totales salen de la corrida con Qwen entero en MELINA.
$baSim = [double]$ps.computo_tg_ms * $bwM
Cerca $baSim $baQ 'bytes activos del simulador contra los del GGUF medido (totales)'
$salidaB = [double]$perfil.vocab * [double]$perfil.hidden * [double]$perfil.bits.resto / 8.0
$capaB = ($baSim - $salidaB) / 48.0
$bytesP = $capP * $capaB
$bytesM = $capM * $capaB + $salidaB
$xP = $bytesP / $bwP
$xM = $bytesM / $bwM
Cerca ($aMs + $xP + $xM) $pc.computo_tg_ms 'computo del simulador (24/24)'
$viajes = [double]$dos.ajustes.viajes_por_token_rpc
Cerca $viajes $pc.viajes_por_token_rpc 'viajes por token'
$rtt = [double]$pc.rtt_ms_wifi_maximo
$bw = [double]$pc.ancho_banda_mbps
$saltos = 2.0   # grande::saltos_anillo([24, 24]); abajo se verifica contra el total
$msSalto = [double]$perfil.hidden * 4.0 * 8.0 / ($bw * 1e3)   # RedGrande::ms_salto(hidden, 1)
$bytesRet = 607744.0   # bytes_retorno_por_token de [dos_maquinas] (vocab 151936 x 4 B)
$tomlRet = [double]::Parse([regex]::Match($tomlc, '(?m)^bytes_retorno_por_token\s*=\s*([0-9.]+)').Groups[1].Value, $inv)
Cerca $bytesRet $tomlRet 'bytes de retorno del TOML'
$tViajes = $viajes * $rtt
$tSaltos = $saltos * $msSalto
$tLogits = $bytesRet * 8.0 / ($bw * 1e3)
$red = $tViajes + $tSaltos + $tLogits
$totalSim = $pc.computo_tg_ms + $red
Cerca $totalSim $pc.redes[0].tg_ms 'tg_ms total de la prediccion de cable con logits'

Write-Host "`n== 1. Desglose de la prediccion de cable con logits (sim/escenarios/grande-qwen/cable-con-logits.toml) =="
Write-Host ("principal : {0} capas, {1} MB activos/token, bw_bytes_ms = {2} (de calibracion.json nodos.principal.ms_token_tg = {3} ms, OLMoE config A, {4} MB activos) -> {5} ms" -f $capP, (F ($bytesP / 1e6) 1), (F $bwP 0), (F $msTgP 4), (F ($baO / 1e6) 1), (F $xP 3))
Write-Host ("MELINA    : {0} capas + salida, {1} MB activos/token, bw_bytes_ms = {2} (nodos.melina.ms_token_tg = {3} ms, OLMoE config D) -> {4} ms" -f $capM, (F ($bytesM / 1e6) 1), (F $bwM 0), (F $msTgM 4), (F $xM 3))
Write-Host ("a_ms      : {0} ms (a_ms de grande-qwen/cable-con-logits.toml)" -f (F $aMs 3))
Write-Host ("computo   : {0} ms (= computo_tg_ms de la salida: {1})" -f (F ($aMs + $xP + $xM) 3), (F $pc.computo_tg_ms 3))
Write-Host ("viajes x RTT : {0} x {1} ms = {2} ms (viajes de simulacion-dos-nodos.json ajustes.viajes_por_token_rpc; RTT de [dos_maquinas].rtt_ms)" -f (F $viajes 4), (F $rtt 1), (F $tViajes 3))
Write-Host ("saltos       : {0} x {1} ms = {2} ms (hidden {3}, {4} Mbps)" -f $saltos, (F $msSalto 4), (F $tSaltos 3), $perfil.hidden, (F $bw 0))
Write-Host ("logits       : {0} B x 8 / {1} Mbps = {2} ms" -f (F $bytesRet 0), (F $bw 0), (F $tLogits 3))
Write-Host ("red total    : {0} ms ; total simulado = {1} ms = {2} tok/s (salida: {3} ms)" -f (F $red 3), (F $totalSim 3), (F (1000 / $totalSim) 3), (F $pc.redes[0].tg_ms 3))
Write-Host "chico_vs_melina no interviene (el anillo de la prediccion es [principal, melina]; ver prediccion_dos_maquinas en grande_cmd.rs). flops_ms solo afecta al prefill."

# --- 2. Qwen entero en MELINA contra M1, y modelo nulo
$m1ts = [double]$ses.nodo.m1.tg_mediana_tok_s
$m1ms = 1000.0 / $m1ts
$muestras = @($ses.nodo.m1.tg_muestras | ForEach-Object { [double]$_ })
$m1medMs = 1000.0 / (($muestras | Measure-Object -Average).Average)
$simM = [double]$ps.computo_tg_ms
Cerca ($baQ / $bwM) $simM 'bytes activos de Qwen (gguf) contra el simulador'
$nulo = $msTgM * $baQ / $baO
$err = { param($x, $ref) 100.0 * ($x - $ref) / $ref }
Write-Host "`n== 2. Qwen entero en MELINA, sin red (sim/escenarios/grande-qwen/melina-sola.toml) =="
Write-Host ("bytes activos/token: Qwen {0} MB (k={1}, E={2}), OLMoE {3} MB (k={4}, E={5}); razon {6}" -f (F ($baQ / 1e6) 1), $perfil.usados, $perfil.expertos, (F ($baO / 1e6) 1), $kCal, $eCal, (F ($baQ / $baO) 4))
Write-Host ("{0,-46} {1,10} {2,10} {3,12}" -f 'fila', 'ms/token', 'tok/s', 'error vs M1')
$filas = @(
    @('M1 medido (mediana de 5, tg_mediana_tok_s)', $m1ms),
    @('M1 medido (media de las 5 muestras)', $m1medMs),
    @('Simulador (computo_tg_ms, 48 capas en MELINA)', $simM),
    @("Nulo (OLMoE D $(F $msTgM 2) ms x razon de bytes)", $nulo))
foreach ($f in $filas) { Write-Host ("{0,-46} {1,10} {2,10} {3,11}%" -f $f[0], (F $f[1] 2), (F (1000 / $f[1]) 3), (F (& $err $f[1] $m1ms) 1)) }
Write-Host ("M1 muestras tok/s: {0} (hilos {1})" -f (($muestras | ForEach-Object { F $_ 2 }) -join ' '), $ses.nodo.m1.hilos)
Write-Host ("simulador - nulo = {0} ms ({1} puntos de error); {2}" -f (F ($simM - $nulo) 6), (F ((& $err $simM $m1ms) - (& $err $nulo $m1ms)) 6), 'identicos: el nulo es el simulador (bw = bytes OLMoE / ms_tg, a_ms = 0)')

# --- 3. computo implicito en M9
$m9ts = [double]$ses.principal.'m9-m2'.tg_mediana_tok_s
$m9ms = 1000.0 / $m9ts
$impl = $m9ms - $red
$dif = $impl - $pc.computo_tg_ms
$resid = $m9ms - $totalSim
Write-Host "`n== 3. Computo implicito en M9 (cable) =="
Write-Host ("M9 medido      : {0} tok/s = {1} ms/token (principal/m9-m2/tg_mediana_tok_s)" -f (F $m9ts 2), (F $m9ms 3))
Write-Host ("- red (punto 1): {0} ms -> computo implicito = {1} ms" -f (F $red 3), (F $impl 3))
Write-Host ("computo del simulador (punto 1): {0} ms -> implicito - simulador = {1} ms ({2} %)" -f (F $pc.computo_tg_ms 3), (F $dif 3), (F (100 * $dif / $pc.computo_tg_ms) 1))
Write-Host ("residuo de la prediccion (M9 - total simulado): {0} ms ; parte que explica el computo = {1} %  (identidad: la red implicita es la del simulador)" -f (F $resid 3), (F (100 * $dif / $resid) 1))

# --- 4. coherencia M1/2 contra M9
$mitad = $m1ms / 2.0
$paraP = $impl - $mitad
$paraM = $impl - $xP
$bwReq = $bytesP / $paraP / 1e6   # GB/s que necesitaria la principal para mover su mitad en $paraP
Write-Host "`n== 4. Coherencia entre datos medidos (no se resuelve) =="
Write-Host ("M1/2 (MELINA, mitad lineal de M1)        : {0} ms" -f (F $mitad 3))
Write-Host ("computo implicito M9 - M1/2 = principal  : {0} ms (24 capas de Qwen en el i5-6500)" -f (F $paraP 3))
Write-Host ("simulador, principal (24 capas, BW medio con OLMoE A): {0} ms ; BW requerido para {1} ms = {2} GB/s contra {3} GB/s medido con OLMoE (x{4})" -f (F $xP 3), (F $paraP 2), (F $bwReq 2), (F ($bwP / 1e6) 2), (F ($bwReq / ($bwP / 1e6)) 2))
Write-Host ("computo implicito M9 - simulador principal = MELINA : {0} ms contra M1/2 = {1} ms (M1/2 es {2} ms mayor)" -f (F $paraM 3), (F $mitad 3), (F ($mitad - $paraM) 3))
Write-Host ("simulador, MELINA (24 capas + salida): {0} ms" -f (F $xM 3))
Write-Host ("hilos: M1 {0} (nodo/m1/hilos); M9 principal {1} (principal/m9-m2/hilos); hilos de MELINA en M9: sin dato en el JSON" -f $ses.nodo.m1.hilos, $ses.principal.'m9-m2'.hilos)

Remove-Item -Recurse -Force $tmp
