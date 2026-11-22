# Ping "en caliente" (T0.7): N pings seguidos, sin pausa, con System.Net.NetworkInformation.Ping.
# Corre igual en la principal y en MELINA:
#   powershell -ExecutionPolicy Bypass -File ping-caliente.ps1 -Destino 192.168.1.85 -Salida C:\dei-nodo\caliente-melina-actual.json
# Estadisticas iguales a las de prueba-rpc.ps1. Solo ASCII a proposito (PowerShell 5.1 sin BOM).
param(
    [Parameter(Mandatory = $true)][string]$Destino,
    [int]$Cantidad = 200,
    [int]$TiempoMaxMs = 1000,
    [string]$Salida
)
$ErrorActionPreference = 'Stop'

$p = New-Object System.Net.NetworkInformation.Ping
$t = New-Object System.Collections.Generic.List[double]
$estados = @{}
for ($i = 0; $i -lt $Cantidad; $i++) {
    $r = $p.Send($Destino, $TiempoMaxMs)
    $estados["$($r.Status)"] = 1 + [int]$estados["$($r.Status)"]
    if ($r.Status -eq 'Success') { $t.Add([double]$r.RoundtripTime) }
}
if ($t.Count -eq 0) { throw 'Ninguna respuesta.' }
$o = $t | Sort-Object
$n = $o.Count
$mediana = if ($n % 2) { $o[($n - 1) / 2] } else { ($o[$n / 2 - 1] + $o[$n / 2]) / 2 }
$est = [pscustomobject]@{
    destino = $Destino; modo = 'caliente'; enviados = $Cantidad; respuestas = $n; perdidos = $Cantidad - $n
    min_ms = $o[0]; mediana_ms = $mediana; p95_ms = $o[[int][Math]::Round(0.95 * ($n - 1), [MidpointRounding]::AwayFromZero)]; max_ms = $o[$n - 1]
    media_ms = [Math]::Round(($t | Measure-Object -Average).Average, 2)
    pct_mayor_50ms = [Math]::Round(100.0 * @($t | Where-Object { $_ -gt 50 }).Count / $n, 1)
    estados = $estados
    muestras_ms = @($t)
}
if ($Salida) {
    [IO.File]::WriteAllText($Salida, ($est | ConvertTo-Json -Depth 4), (New-Object Text.UTF8Encoding $false))
    "Guardado en $Salida"
}
$est | Select-Object -Property * -ExcludeProperty muestras_ms | Format-List
