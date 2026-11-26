# T1.4b: arma la tabla (docs/reportes/T1.4b-crudos/tabla.md) desde los crudos. Solo ASCII (PowerShell 5.1).
$d = Join-Path $PSScriptRoot '..\docs\reportes\T1.4b-crudos'
$inv = [Globalization.CultureInfo]::InvariantCulture
function Tps($id) {
    $f = Join-Path $d "$id.json"; if (-not (Test-Path $f)) { return $null }
    $j = Get-Content $f -Raw | ConvertFrom-Json
    if ($id -like 'A*') { ($j | Where-Object { $_.n_gen -gt 0 } | ForEach-Object { $_.samples_ts } | ForEach-Object { [double]$_ }) } else { [double]$j.tg_bloques_tps[0] }
}
$marcas = Import-Csv (Join-Path $d 'marcas.csv')
$l = @('| Corrida | tg 128 (tok/s) | segundos totales | RAM libre al terminar (GB) |', '|---|---|---|---|')
foreach ($m in $marcas) {
    $t = Tps $m.id
    $v = if ($m.id -like 'A0*') { 'ver crudo (tg32 x5)' } elseif ($null -ne $t) { ($t | ForEach-Object { $_.ToString('0.00', $inv) }) -join ' / ' } else { 'n/d' }
    $l += "| $($m.id) | $v | $($m.segundos) | $($m.ram_libre_gb_despues) |"
}
$a = 1, 2, 3 | ForEach-Object { Tps "A$_" } | Where-Object { $null -ne $_ }
$b = 1, 2, 3 | ForEach-Object { Tps "B$_" } | Where-Object { $null -ne $_ }
if ($a -and $b) { $l += ''; $l += "Media A = $((($a | Measure-Object -Average).Average).ToString('0.00', $inv)) tok/s; media B = $((($b | Measure-Object -Average).Average).ToString('0.00', $inv)) tok/s; A/B = $((($a | Measure-Object -Average).Average / ($b | Measure-Object -Average).Average).ToString('0.00', $inv))" }
$l | Set-Content (Join-Path $d 'tabla.md') -Encoding UTF8
$l
