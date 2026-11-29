# T1.13: una unidad de medicion para un ejecutable: (1) `dei bloque medir --entero` y (2) `dei nodo` + `dei red generar`
# (OLMoE, 2 procesos locales, como T1.3c con bloques precargados). Crudos tal cual en
# docs/reportes/T1.13-crudos/<Etiqueta>/. Maquina sola; las claves van a %TEMP%.
param(
    [Parameter(Mandatory)][string]$Etiqueta,
    [Parameter(Mandatory)][string]$Dei,
    [int]$Hilos = 4,
    [string]$Modelo = 'D:\dev\modelos\OLMoE-1B-7B-0924-Q4_K_M.gguf',
    [string]$Bloques = 'D:\dev\modelos\bloques'
)
$ErrorActionPreference = 'Stop'
$Salida = "D:\dev\dei\docs\reportes\T1.13-crudos\$Etiqueta"
New-Item -ItemType Directory -Force $Salida | Out-Null
$o = & $Dei bloque medir --entero $Modelo --tokens 128 --repeticiones 3 --hilos $Hilos 2> (Join-Path $Salida 'bloque-medir.err')
$o | Set-Content -Encoding utf8 (Join-Path $Salida 'bloque-medir.json')

$Claves = Join-Path $env:TEMP "dei-t113-$Etiqueta"
New-Item -ItemType Directory -Force $Claves | Out-Null
$sc = Join-Path $Bloques 'olmoe-0-7-sc.gguf'
$b2 = Join-Path $Bloques 'olmoe-8-15.gguf'
$sha = (Get-FileHash $b2 -Algorithm SHA256).Hash.ToLower()
$errNodo = Join-Path $Salida 'nodo.err'
$nodo = Start-Process -FilePath $Dei -ArgumentList @('nodo', '--escuchar', '/ip4/127.0.0.1/tcp/0', '--clave', (Join-Path $Claves 'nodo.key'), '--hilos', $Hilos) -RedirectStandardError $errNodo -RedirectStandardOutput (Join-Path $Salida 'nodo.out') -PassThru -WindowStyle Hidden
try {
    $dir = $null
    for ($i = 0; $i -lt 100 -and -not $dir; $i++) {
        Start-Sleep -Milliseconds 200
        $l = Get-Content $errNodo -ErrorAction SilentlyContinue | Where-Object { $_ -match '^escuchando en .*/p2p/\S{40,}$' } | Select-Object -First 1
        if ($l) { $dir = $l.Substring('escuchando en '.Length).Trim() }
    }
    if (-not $dir) { throw 'el nodo no dijo donde escucha' }
    $plan = Join-Path $Salida 'plan.toml'
    $m = $Modelo.Replace('\', '/'); $p0 = $sc.Replace('\', '/'); $p1 = $b2.Replace('\', '/')
    [IO.File]::WriteAllText($plan, "modelo = '$m'`n[primer_bloque]`nruta = '$p0'`nhasta = 7`n[[nodos]]`nmultiaddr = '$dir'`nruta = '$p1'`ndesde = 8`nhasta = 15`nsha256 = '$sha'`n", (New-Object Text.UTF8Encoding($false)))
    $clave = Join-Path $Claves 'coord.key'
    function Generar($nombre) {
        $ErrorActionPreference = 'Continue'
        $out = & $Dei red generar --plan $plan --prompt 'The' --tokens 129 --formato f32 --hilos $Hilos --clave $clave 2>> (Join-Path $Salida 'generar.err')
        if ($LASTEXITCODE -ne 0) { throw 'generar fallo' }
        if ($nombre) { ($out | Select-Object -Last 1) | Set-Content -Encoding utf8 (Join-Path $Salida $nombre) }
    }
    Generar $null   # calentamiento: carga el bloque en el nodo; no se registra
    for ($r = 1; $r -le 3; $r++) { Generar "generar-$r.json" }
} finally {
    Stop-Process -Id $nodo.Id -Force -ErrorAction SilentlyContinue
}
'listo' | Set-Content (Join-Path $Salida 'FIN.txt')
