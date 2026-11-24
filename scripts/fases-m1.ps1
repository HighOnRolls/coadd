# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
#
# T0.8i: GB leidos del disco de M1 en las ventanas de pp64, tg32 y "fuera de ambas".
# Uso: powershell -NoProfile -File scripts/fases-m1.ps1 -Dir 'D:/dev/dei-resultados/real'
# Ventanas: [test_time, test_time + suma(samples_ns)], sin calentamiento (ver reporte T0.8i).
# Unidades: GB = 1e9 bytes, MB = 1e6 bytes, KB = 1e3 bytes.

param(
    [Parameter(Mandatory = $true)] [string] $Dir,
    [double] $GBs = 1.709,        # velocidad del lector sin cache (prueba-muestreador), GB/s
    [double] $TokS = 5.24,        # tg de M1 reportado en T0.8h, tok/s
    [string] $Bench = 'm1-bench.json',
    [string] $Csv = 'm1-disco.csv'
)

$ErrorActionPreference = 'Stop'
$inv = [Globalization.CultureInfo]::InvariantCulture
$sty = [Globalization.DateTimeStyles]::None

# --- llama-bench: pp64 y tg32 ---
$bj = Get-Content -Encoding UTF8 -Raw (Join-Path $Dir $Bench) | ConvertFrom-Json
$pp = $bj | Where-Object { $_.n_prompt -eq 64 -and $_.n_gen -eq 0 }
$tg = $bj | Where-Object { $_.n_gen -eq 32 -and $_.n_prompt -eq 0 }
if (-not $pp -or -not $tg) { throw 'No encontre pp64 y tg32 en el JSON.' }
foreach ($x in @($pp, $tg)) {
    if (-not $x.test_time) { throw 'Falta test_time: no se pueden armar ventanas (ver reporte).' }
}

function Get-Inicio($test) {
    return ([DateTimeOffset]::Parse([string]$test.test_time, $inv, $sty))
}
$ppOff = Get-Inicio $pp
$tgOff = Get-Inicio $tg
$ppIni = $ppOff.UtcDateTime
$tgIni = $tgOff.UtcDateTime
$ppFin = $ppIni.AddSeconds((@($pp.samples_ns) | ForEach-Object { [double]$_ } | Measure-Object -Sum).Sum / 1e9)
$tgFin = $tgIni.AddSeconds((@($tg.samples_ns) | ForEach-Object { [double]$_ } | Measure-Object -Sum).Sum / 1e9)
$ppReps = @($pp.samples_ns).Count
$tgReps = @($tg.samples_ns).Count

# --- muestreo de disco ---
$rows = Import-Csv -Encoding UTF8 -LiteralPath (Join-Path $Dir $Csv)
$offsets = @{}
$muestras = New-Object System.Collections.ArrayList
$prevT = $null
foreach ($r in $rows) {
    $dto = [DateTimeOffset]::Parse([string]$r.t, $inv, $sty)
    $offsets[$dto.Offset.ToString()] = $true
    $t = $dto.UtcDateTime
    # dt: tiempo real desde la muestra anterior (la primera usa 1 s nominal)
    if ($prevT -eq $null) { $dt = 1.0 } else { $dt = ($t - $prevT).TotalSeconds }
    $prevT = $t
    [void]$muestras.Add([pscustomobject]@{
        T     = $t
        Bytes = [double]$r.bytes_leidos_s
        Lect  = [double]$r.lecturas_s
        Dt    = $dt
    })
}

function Get-Ventana($nombre, $ini, $fin, $filas) {
    $n = @($filas).Count
    if ($n -eq 0) { throw "Ventana $nombre sin muestras." }
    $bytes = ($filas | ForEach-Object { $_.Bytes * $_.Dt } | Measure-Object -Sum).Sum
    $lectT = ($filas | ForEach-Object { $_.Lect * $_.Dt } | Measure-Object -Sum).Sum
    $mbs = ($filas | Measure-Object -Property Bytes -Average).Average / 1e6
    $lps = ($filas | Measure-Object -Property Lect -Average).Average
    $kbl = if ($lectT -gt 0) { $bytes / $lectT / 1e3 } else { 0 }
    return [pscustomobject]@{
        Ventana          = $nombre
        Inicio_UTC       = if ($ini) { $ini.ToString('HH:mm:ss') } else { '(resto)' }
        Fin_UTC          = if ($fin) { $fin.ToString('HH:mm:ss') } else { '(resto)' }
        Muestras         = $n
        GB_leidos        = [math]::Round($bytes / 1e9, 3)
        MBs_media        = [math]::Round($mbs, 1)
        Lecturas_s_media = [math]::Round($lps, 1)
        KB_por_lectura   = [math]::Round($kbl, 1)
    }
}

# Muestra dentro de la ventana si su t cae en [ini, fin] (borde incluido)
$enPp = @($muestras | Where-Object { $_.T -ge $ppIni -and $_.T -le $ppFin })
$enTg = @($muestras | Where-Object { $_.T -ge $tgIni -and $_.T -le $tgFin })
$fuera = @($muestras | Where-Object { -not ($_.T -ge $ppIni -and $_.T -le $ppFin) -and -not ($_.T -ge $tgIni -and $_.T -le $tgFin) })

$tabla = @(
    (Get-Ventana 'pp64' $ppIni $ppFin $enPp),
    (Get-Ventana 'tg32' $tgIni $tgFin $enTg),
    (Get-Ventana 'fuera' $null $null $fuera)
)

# --- GB por token y tiempo de disco por token ---
$gbTok = $tabla[1].GB_leidos / (32 * $tgReps)
$msTok = $gbTok / $GBs * 1000
$msLimite = 1000 / $TokS
$pct = $msTok / $msLimite * 100
$mbsTg = $tabla[1].MBs_media

$deriv = [pscustomobject]@{
    Tokens_tg          = 32 * $tgReps
    GB_por_token_tg    = [math]::Round($gbTok, 4)
    Disco_ms_por_token = [math]::Round($msTok, 1)
    Limite_ms_token    = [math]::Round($msLimite, 1)
    Pct_del_tiempo     = [math]::Round($pct, 1)
}

Write-Output '== Zona horaria y ventanas (UTC) =='
Write-Output ("test_time pp64: {0} (offset {1}) -> inicio {2:o}, fin {3:o}, reps {4}" -f $pp.test_time, $ppOff.Offset, $ppIni, $ppFin, $ppReps)
Write-Output ("test_time tg32: {0} (offset {1}) -> inicio {2:o}, fin {3:o}, reps {4}" -f $tg.test_time, $tgOff.Offset, $tgIni, $tgFin, $tgReps)
Write-Output ("offsets en {0}: {1}; comparacion hecha en UTC" -f $Csv, (($offsets.Keys | Sort-Object) -join ', '))
Write-Output ''
Write-Output '== Tabla por ventana =='
$tabla | Format-Table -AutoSize | Out-String -Width 200 | Write-Output
Write-Output '== Tg: tiempo de disco por token =='
$deriv | Format-Table -AutoSize | Out-String -Width 200 | Write-Output

# --- predicciones (Opus, registradas antes de calcular) ---
Write-Output '== Predicciones =='
$p1 = ($gbTok -ge 0.10 -and $gbTok -le 0.27)
$p2 = ($mbsTg -ge 500)
Write-Output ("GB/token tg en [0,10; 0,27]: {0} ({1})" -f $(if ($p1) { 'cumplida' } else { 'no cumplida' }), [math]::Round($gbTok, 4))
Write-Output ("MB/s medio en tg >= 500: {0} ({1})" -f $(if ($p2) { 'cumplida' } else { 'no cumplida' }), $mbsTg)
if ($gbTok -lt 0.05) { Write-Output 'GB/token < 0,05: M1 NO estaba limitado por disco.' }
