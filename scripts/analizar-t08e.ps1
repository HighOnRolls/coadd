# T0.8e: tok/s por repeticion y GB leidos del disco por token generado, solo en la fase de generacion.
# Uso: powershell -File scripts/analizar-t08e.ps1 -Tag hdd -Disco read_d   (Disco: read_d o read_c)
# Fase tg = desde la muestra en que aparece la fila de pp en stderr (filas_stderr >= 1) hasta la que trae la de tg (>= 2),
# resolucion 1 s. Las 5 reps se acomodan una tras otra hacia atras desde el fin, con samples_ns del JSON; lo que sobra al
# principio es el warmup de llama-bench. Solo ASCII (PowerShell 5.1).
param([string]$Tag = "hdd", [string]$Disco = "read_d", [string]$Dir = "D:/dev/dei/resultados")
$ErrorActionPreference = "Stop"
$ci = [Globalization.CultureInfo]::InvariantCulture
$csv = Import-Csv "$Dir/t08e-qwen-$Tag-disco.csv"
$t = $csv | ForEach-Object { ([datetimeoffset]::Parse($_.t, $ci)).UtcDateTime.Ticks / 1e7 }   # segundos
$r = $csv | ForEach-Object { [double]$_.$Disco }
# bytes acumulados al final de cada muestra; cada muestra cubre (t[i]-1 s, t[i]]
$cum = @(0.0); for ($i = 0; $i -lt $r.Count; $i++) { $cum += $cum[-1] + $r[$i] }
function Get-Cum([double]$x) {   # bytes acumulados hasta el instante x (interpolado lineal)
    if ($x -le $t[0] - 1) { return 0.0 }
    for ($i = 0; $i -lt $t.Count; $i++) { if ($x -le $t[$i]) { return $cum[$i] + $r[$i] * ($x - ($t[$i] - 1)) } }
    return $cum[-1]
}
$iPp = [array]::IndexOf(@($csv.filas_stderr | ForEach-Object { [int]$_ }), 1)
$iTg = [array]::IndexOf(@($csv.filas_stderr | ForEach-Object { [int]$_ }), 2)
if ($iPp -lt 0 -or $iTg -lt 0) { throw "no se vieron las dos filas de stderr (pp y tg)" }
$tg = (Get-Content "$Dir/t08e-qwen-$Tag.json" -Raw | ConvertFrom-Json) | Where-Object { $_.n_gen -gt 0 }
$fin = $t[$iTg]; $reps = @()
for ($k = $tg.samples_ns.Count - 1; $k -ge 0; $k--) {
    $ini = $fin - $tg.samples_ns[$k] / 1e9
    $gb = (Get-Cum $fin) - (Get-Cum $ini)
    $reps = , [pscustomobject]@{ rep = $k + 1; tg_ts = $tg.samples_ts[$k]; seg = [math]::Round($tg.samples_ns[$k] / 1e9, 1); gb_tok = [math]::Round($gb / 1e9 / $tg.n_gen, 4) } + $reps
    $fin = $ini
}
function Mediana($v) { $s = @($v | Sort-Object); $n = $s.Count; if ($n % 2) { $s[($n - 1) / 2] } else { ($s[$n / 2 - 1] + $s[$n / 2]) / 2 } }
$ts = $reps.tg_ts; $gbt = $reps.gb_tok
[pscustomobject]@{
    tag = $Tag; disco = $Disco; fase_tg_seg = [math]::Round($t[$iTg] - $t[$iPp], 1)
    tg_ts = [pscustomobject]@{ mediana = Mediana $ts; min = ($ts | Measure-Object -Minimum).Minimum; max = ($ts | Measure-Object -Maximum).Maximum
        max_sobre_min = [math]::Round(($ts | Measure-Object -Maximum).Maximum / ($ts | Measure-Object -Minimum).Minimum, 2) }
    gb_por_token = [pscustomobject]@{ mediana = Mediana $gbt; min = ($gbt | Measure-Object -Minimum).Minimum; max = ($gbt | Measure-Object -Maximum).Maximum }
    reps = $reps
} | ConvertTo-Json -Depth 5
