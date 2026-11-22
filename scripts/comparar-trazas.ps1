# Compara las trazas de ruteo (.jsonl de `dei trazar`) de dos equipos, prompt por prompt. Solo hechos.
#   .\scripts\comparar-trazas.ps1 -A trazas\DESKTOP-3HOB43F -B resultados\melina\...\trazas\MELINA -Salida comparacion.json
# Por cada prompt informa:
#   - tokens del prompt: cuantos difieren y desde que posicion;
#   - tokens generados: desde que posicion difieren (desde ahi los contextos ya no son iguales);
#   - ruteo (conjunto de 8 expertos por token y capa): cuantos pares token x capa difieren, y desde donde.
#     Solo se compara el ruteo donde el contexto es el mismo: el prompt entero y los generados antes del primer token distinto.
#   - pesos: diferencia absoluta maxima y media entre los pesos de los expertos comunes.
# Solo ASCII a proposito (PowerShell 5.1 sin BOM).
param(
    [Parameter(Mandatory = $true)][string]$A,
    [Parameter(Mandatory = $true)][string]$B,
    [string]$Salida
)
$ErrorActionPreference = 'Stop'

function Leer-Traza([string]$ruta) { Get-Content -LiteralPath $ruta -Encoding UTF8 | Where-Object { $_.Trim() } | ForEach-Object { $_ | ConvertFrom-Json } }

$resultado = @()
$archivos = Get-ChildItem -LiteralPath $A -Filter *.jsonl | Sort-Object Name
foreach ($fa in $archivos) {
    $nombre = $fa.BaseName
    $rb = Join-Path $B $fa.Name
    if (-not (Test-Path -LiteralPath $rb)) { Write-Warning "$($fa.Name): no esta en $B"; continue }
    $la = @(Leer-Traza $fa.FullName)
    $lb = @(Leer-Traza $rb)
    $n = [Math]::Min($la.Count, $lb.Count)

    $primerTokenPrompt = $null; $difTokPrompt = 0; $nPrompt = 0
    $primerTokenGen = $null; $nGen = 0
    $pares = 0; $difConjunto = 0; $difSoloOrden = 0; $primeraRuteo = $null; $rutPos = $null; $rutCapa = $null; $rutFase = $null
    # Mismos conteos separados por fase: prompt (contexto identico por construccion) y generado.
    $cnt = @{ prompt = @(0, 0, 0); generado = @(0, 0, 0) }   # pares, conjunto distinto, solo orden distinto
    $sumaDifPeso = 0.0; $maxDifPeso = 0.0; $nPesos = 0
    $pesoFase = @{ prompt = @(0.0, 0.0, 0, 0); generado = @(0.0, 0.0, 0, 0) }   # maximo, suma, comparados, exactamente iguales
    $divergio = $false   # tras el primer token generado distinto, el contexto cambia: ya no se compara el ruteo

    for ($i = 0; $i -lt $n; $i++) {
        $x = $la[$i]; $y = $lb[$i]
        if ($x.fase -ne $y.fase -or $x.pos -ne $y.pos) { Write-Warning "$nombre linea $($i): fase/posicion distinta ($($x.fase) $($x.pos) vs $($y.fase) $($y.pos))"; break }
        if ($x.fase -eq 'prompt') {
            $nPrompt++
            if ($x.token -ne $y.token) { $difTokPrompt++; if ($null -eq $primerTokenPrompt) { $primerTokenPrompt = $x.pos } }
        } else {
            $nGen++
            if ($x.token -ne $y.token -and $null -eq $primerTokenGen) { $primerTokenGen = $x.pos }
        }
        if ($divergio) { continue }
        # El token generado en esta posicion se produjo con el mismo contexto, asi que su ruteo es comparable;
        # el siguiente ya no, si este token difiere.
        for ($c = 0; $c -lt $x.expertos.Count; $c++) {
            $ea = @($x.expertos[$c]); $eb = @($y.expertos[$c])
            $pares++; $cnt[$x.fase][0]++
            $sa = ($ea | Sort-Object) -join ','; $sb = ($eb | Sort-Object) -join ','
            if ($sa -ne $sb) {
                $difConjunto++; $cnt[$x.fase][1]++
                if ($null -eq $primeraRuteo) { $primeraRuteo = "$($x.fase) pos $($x.pos) capa $c"; $rutPos = $x.pos; $rutCapa = $c; $rutFase = $x.fase }
            } elseif (($ea -join ',') -ne ($eb -join ',')) { $difSoloOrden++; $cnt[$x.fase][2]++ }
            # pesos por id de experto, solo los comunes
            $pa = @{}; $pb = @{}
            for ($k = 0; $k -lt $ea.Count; $k++) { $pa[[string]$ea[$k]] = [double]$x.pesos[$c][$k] }
            for ($k = 0; $k -lt $eb.Count; $k++) { $pb[[string]$eb[$k]] = [double]$y.pesos[$c][$k] }
            foreach ($id in $pa.Keys) {
                if ($pb.ContainsKey($id)) {
                    $d = [Math]::Abs($pa[$id] - $pb[$id]); $sumaDifPeso += $d; $nPesos++
                    if ($d -gt $maxDifPeso) { $maxDifPeso = $d }
                    $pf = $pesoFase[$x.fase]; if ($d -gt $pf[0]) { $pf[0] = $d }; $pf[1] += $d; $pf[2]++
                    if ($d -eq 0) { $pf[3]++ }
                }
            }
        }
        if ($x.fase -eq 'generado' -and $x.token -ne $y.token) { $divergio = $true }
    }
    $r = [pscustomobject]@{
        prompt = $nombre; lineas_a = $la.Count; lineas_b = $lb.Count
        tokens_prompt_comparados = $nPrompt; tokens_prompt_distintos = $difTokPrompt; primer_token_prompt_distinto = $primerTokenPrompt
        tokens_generados_comparados = $nGen; primer_generado_distinto = $primerTokenGen
        # pos es absoluta (largo del prompt + k); este es k, contado desde 0 entre los generados.
        primer_generado_distinto_idx = $(if ($null -ne $primerTokenGen) { $primerTokenGen - $nPrompt } else { $null })
        pares_token_capa_comparados = $pares; pares_con_conjunto_distinto = $difConjunto; pares_con_solo_orden_distinto = $difSoloOrden
        primer_ruteo_distinto = $primeraRuteo
        # Dos cosas distintas: el primer TOKEN generado que difiere (primer_generado_distinto_idx) y el primer PAR
        # token x capa cuyo ruteo difiere (aca). Ambos como k contado desde 0 entre los generados.
        primer_par_ruteo_distinto_fase = $rutFase
        primer_par_ruteo_distinto_k = $(if ($rutFase -eq 'generado') { $rutPos - $nPrompt } elseif ($null -ne $rutPos) { $rutPos } else { $null })
        primer_par_ruteo_distinto_capa = $rutCapa
        prompt_pares = $cnt['prompt'][0]; prompt_conjunto_distinto = $cnt['prompt'][1]; prompt_solo_orden_distinto = $cnt['prompt'][2]
        generado_pares = $cnt['generado'][0]; generado_conjunto_distinto = $cnt['generado'][1]; generado_solo_orden_distinto = $cnt['generado'][2]
        prompt_pesos_comparados = $pesoFase['prompt'][2]; prompt_pesos_iguales = $pesoFase['prompt'][3]; prompt_peso_dif_abs_max = [Math]::Round($pesoFase['prompt'][0], 8)
        generado_pesos_comparados = $pesoFase['generado'][2]; generado_pesos_iguales = $pesoFase['generado'][3]; generado_peso_dif_abs_max = [Math]::Round($pesoFase['generado'][0], 8)
        peso_dif_abs_max = [Math]::Round($maxDifPeso, 6)
        peso_dif_abs_media = $(if ($nPesos) { [Math]::Round($sumaDifPeso / $nPesos, 6) } else { $null })
    }
    $resultado += $r
}
# Dos tablas angostas (una sola se cortaba en consolas no interactivas).
$resultado | Select-Object prompt,
    @{ n = 'tokPromptDist'; e = { $_.tokens_prompt_distintos } },
    @{ n = '1erTokGenDist(k)'; e = { $_.primer_generado_distinto_idx } },
    @{ n = 'pares'; e = { $_.pares_token_capa_comparados } },
    @{ n = 'difConjunto'; e = { $_.pares_con_conjunto_distinto } },
    @{ n = 'difOrden'; e = { $_.pares_con_solo_orden_distinto } } | Format-Table -AutoSize | Out-String -Width 200 | Write-Host
$resultado | Select-Object prompt,
    @{ n = 'promptConj'; e = { $_.prompt_conjunto_distinto } },
    @{ n = 'promptOrd'; e = { $_.prompt_solo_orden_distinto } },
    @{ n = 'genConj'; e = { $_.generado_conjunto_distinto } },
    @{ n = 'genOrd'; e = { $_.generado_solo_orden_distinto } },
    @{ n = '1erParRuteoDist(k,capa)'; e = { if ($null -ne $_.primer_par_ruteo_distinto_capa) { "$($_.primer_par_ruteo_distinto_fase) k=$($_.primer_par_ruteo_distinto_k) capa=$($_.primer_par_ruteo_distinto_capa)" } } },
    @{ n = 'pesoMax'; e = { $_.peso_dif_abs_max } } | Format-Table -AutoSize | Out-String -Width 200 | Write-Host
if ($Salida) {
    [IO.File]::WriteAllText($Salida, ($resultado | ConvertTo-Json -Depth 4), (New-Object Text.UTF8Encoding $false))
    "Guardado en $Salida"
}
