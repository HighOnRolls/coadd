# Detalle de los pares token x capa cuyo conjunto de 8 expertos difiere entre dos equipos (trazas de `dei trazar`).
#   .\scripts\detalle-diferencias-ruteo.ps1 -A trazas\DESKTOP-3HOB43F -B <trazas de la otra PC> -Salida detalle.json
# Poblacion: la misma de comparar-trazas.ps1 (el prompt entero y los generados hasta el primer token distinto, inclusive).
# Por cada par con conjunto distinto:
#   - cuantos expertos difieren (|A \ B|);
#   - de los que salen (estan en A y no en B): posicion en el top-8 de A (0 = el de mayor peso) y su peso en A;
#   - de los que entran (estan en B y no en A): posicion en el top-8 de B y su peso en B.
# Las trazas guardan los expertos ordenados de mayor a menor peso (verificado), asi que la posicion es el ranking.
# Con mas de un experto distinto, los que salen y los que entran se emparejan por orden de peso para la diferencia.
# Solo hechos: no interpreta si son casi empates.
param(
    [Parameter(Mandatory = $true)][string]$A,
    [Parameter(Mandatory = $true)][string]$B,
    [string]$Salida
)
$ErrorActionPreference = 'Stop'

function Leer-Traza([string]$ruta) { Get-Content -LiteralPath $ruta -Encoding UTF8 | Where-Object { $_.Trim() } | ForEach-Object { $_ | ConvertFrom-Json } }
function Estad([double[]]$v) {
    if ($v.Count -eq 0) { return $null }
    $o = $v | Sort-Object; $n = $o.Count
    $med = if ($n % 2) { $o[($n - 1) / 2] } else { ($o[$n / 2 - 1] + $o[$n / 2]) / 2 }
    [pscustomobject]@{ n = $n; min = [Math]::Round($o[0], 5); mediana = [Math]::Round($med, 5); media = [Math]::Round(($v | Measure-Object -Average).Average, 5); max = [Math]::Round($o[-1], 5) }
}

$pares = New-Object System.Collections.Generic.List[object]
foreach ($fa in (Get-ChildItem -LiteralPath $A -Filter *.jsonl | Sort-Object Name)) {
    $rb = Join-Path $B $fa.Name
    if (-not (Test-Path -LiteralPath $rb)) { Write-Warning "$($fa.Name): no esta en $B"; continue }
    $la = @(Leer-Traza $fa.FullName); $lb = @(Leer-Traza $rb)
    $divergio = $false
    for ($i = 0; $i -lt [Math]::Min($la.Count, $lb.Count); $i++) {
        if ($divergio) { break }
        $x = $la[$i]; $y = $lb[$i]
        for ($c = 0; $c -lt $x.expertos.Count; $c++) {
            $ea = @($x.expertos[$c] | ForEach-Object { [int]$_ }); $eb = @($y.expertos[$c] | ForEach-Object { [int]$_ })
            if ((($ea | Sort-Object) -join ',') -eq (($eb | Sort-Object) -join ',')) { continue }
            $sale = @(); $entra = @()
            for ($k = 0; $k -lt $ea.Count; $k++) { if ($ea[$k] -notin $eb) { $sale += [pscustomobject]@{ pos = $k; peso = [double]$x.pesos[$c][$k] } } }
            for ($k = 0; $k -lt $eb.Count; $k++) { if ($eb[$k] -notin $ea) { $entra += [pscustomobject]@{ pos = $k; peso = [double]$y.pesos[$c][$k] } } }
            $sale = @($sale | Sort-Object peso -Descending); $entra = @($entra | Sort-Object peso -Descending)
            $difs = @(); for ($k = 0; $k -lt $sale.Count; $k++) { $difs += [Math]::Abs($sale[$k].peso - $entra[$k].peso) }
            $pares.Add([pscustomobject]@{
                prompt = $fa.BaseName; fase = $x.fase; pos = $x.pos; capa = $c; n_dif = $sale.Count
                sale_pos = @($sale | ForEach-Object { $_.pos }); sale_peso = @($sale | ForEach-Object { $_.peso })
                entra_pos = @($entra | ForEach-Object { $_.pos }); entra_peso = @($entra | ForEach-Object { $_.peso })
                dif_peso = $difs; peso_top1_a = [double]$x.pesos[$c][0]; peso_octavo_a = [double]$x.pesos[$c][7]
            })
        }
        if ($x.fase -eq 'generado' -and $x.token -ne $y.token) { $divergio = $true }
    }
}

$sale_pos = @($pares | ForEach-Object { $_.sale_pos } | ForEach-Object { $_ })
$entra_pos = @($pares | ForEach-Object { $_.entra_pos } | ForEach-Object { $_ })
$sale_peso = @($pares | ForEach-Object { $_.sale_peso } | ForEach-Object { $_ })
$entra_peso = @($pares | ForEach-Object { $_.entra_peso } | ForEach-Object { $_ })
$dif_peso = @($pares | ForEach-Object { $_.dif_peso } | ForEach-Object { $_ })
$rel = @($pares | ForEach-Object { for ($k = 0; $k -lt $_.sale_peso.Count; $k++) { $_.sale_peso[$k] / $_.peso_top1_a } })
$hist = { param($v) $h = [ordered]@{}; foreach ($k in 0..7) { $h["$k"] = @($v | Where-Object { $_ -eq $k }).Count }; $h }

# Recorte sin arrastre: por cada token, solo la primera capa donde el conjunto difiere (las capas siguientes del mismo
# token reciben un estado ya distinto, asi que no son eventos independientes).
$primeras = @($pares | Group-Object { "$($_.prompt)|$($_.pos)" } | ForEach-Object { $_.Group | Sort-Object capa | Select-Object -First 1 })
$p_sale_pos = @($primeras | ForEach-Object { $_.sale_pos } | ForEach-Object { $_ })
$p_dif = @($primeras | ForEach-Object { $_.dif_peso } | ForEach-Object { $_ })
$p_sale_peso = @($primeras | ForEach-Object { $_.sale_peso } | ForEach-Object { $_ })

$res = [pscustomobject]@{
    pares_con_conjunto_distinto = $pares.Count
    primera_capa_por_token = [pscustomobject]@{
        tokens_con_diferencia = $primeras.Count
        expertos_distintos = [pscustomobject]@{ n1 = @($primeras | Where-Object n_dif -eq 1).Count; n2 = @($primeras | Where-Object n_dif -eq 2).Count; n3_o_mas = @($primeras | Where-Object n_dif -ge 3).Count }
        posicion_en_top8_del_que_sale_en_A = & $hist $p_sale_pos
        peso_del_que_sale_en_A = Estad $p_sale_peso
        dif_abs_peso_sale_vs_entra = Estad $p_dif
        capas = @($primeras | Group-Object capa | Sort-Object { [int]$_.Name } | ForEach-Object { [pscustomobject]@{ capa = [int]$_.Name; tokens = $_.Count } })
    }
    por_prompt = @($pares | Group-Object prompt | Sort-Object Name | ForEach-Object { [pscustomobject]@{ prompt = $_.Name; pares = $_.Count } })
    por_fase = @($pares | Group-Object fase | ForEach-Object { [pscustomobject]@{ fase = $_.Name; pares = $_.Count } })
    expertos_distintos_por_par = [pscustomobject]@{ n1 = @($pares | Where-Object n_dif -eq 1).Count; n2 = @($pares | Where-Object n_dif -eq 2).Count; n3_o_mas = @($pares | Where-Object n_dif -ge 3).Count }
    posicion_en_top8_del_que_sale_en_A = & $hist $sale_pos
    posicion_en_top8_del_que_entra_en_B = & $hist $entra_pos
    peso_del_que_sale_en_A = Estad $sale_peso
    peso_del_que_entra_en_B = Estad $entra_peso
    dif_abs_peso_sale_vs_entra = Estad $dif_peso
    peso_del_que_sale_sobre_el_top1_de_A = Estad $rel
}
if (-not $Salida) { $res | ConvertTo-Json -Depth 6 | Write-Host }
if ($Salida) { [IO.File]::WriteAllText($Salida, ($res | ConvertTo-Json -Depth 6), (New-Object Text.UTF8Encoding $false)); "Guardado en $Salida" }
