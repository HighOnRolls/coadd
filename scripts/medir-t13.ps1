# T1.3 paso 6: velocidad de OLMoE (tg de 128 decodes, 5 repeticiones) en cuatro casos, maquina sola.
#   (a) modelo entero y (b) dos bloques en un proceso: `dei bloque medir` (T1.1b)
#   (c) dos procesos por la red local con f32 y (d) con f16: `dei nodo` + `dei red generar`
# Crudos (tal cual los da la herramienta) en docs/reportes/T1.3-crudos/. Lanzar con Start-Process.
param(
    [string]$Dei = 'D:\dev\cargo-target\release\dei.exe',
    [string]$Modelo = 'D:\dev\modelos\OLMoE-1B-7B-0924-Q4_K_M.gguf',
    [string]$Bloques = 'D:\dev\modelos\bloques',
    [string]$Salida = 'D:\dev\dei\docs\reportes\T1.3-crudos',
    [int]$Repeticiones = 5,
    [int]$Hilos = 4
)
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force $Salida | Out-Null
$sc = Join-Path $Bloques 'olmoe-0-7-sc.gguf'
$b2 = Join-Path $Bloques 'olmoe-8-15.gguf'

# (a) y (b): intercaladas dentro del mismo proceso por `bloque medir`.
if (-not (Test-Path (Join-Path $Salida 'a-b-bloque-medir.json') ) -or (Get-Item (Join-Path $Salida 'a-b-bloque-medir.json')).Length -eq 0) {
& $Dei bloque medir --entero $Modelo --bloques-sin-cabeza $sc $b2 --tokens 128 --repeticiones $Repeticiones --hilos $Hilos > (Join-Path $Salida 'a-b-bloque-medir.json') 2> (Join-Path $Salida 'a-b-bloque-medir.err')
if ($LASTEXITCODE -ne 0) { throw 'bloque medir fallo' }
}

# (c) y (d): un nodo con 8-15 y un generar por repeticion, f32 y f16 intercalados.
$sha = (Get-FileHash $b2 -Algorithm SHA256).Hash.ToLower()
$errNodo = Join-Path $Salida 'nodo.err'
$nodo = Start-Process -FilePath $Dei -ArgumentList @('nodo', '--escuchar', '/ip4/127.0.0.1/tcp/0', '--clave', (Join-Path $Salida 'nodo.key'), '--hilos', $Hilos) -RedirectStandardError $errNodo -RedirectStandardOutput (Join-Path $Salida 'nodo.out') -PassThru -WindowStyle Hidden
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
    $clave = Join-Path $Salida 'coord.key'
    function Generar($formato, $nombre) {
        $ErrorActionPreference = 'Continue'  # el stderr del exe no es un error de PowerShell
        $out = & $Dei red generar --plan $plan --prompt 'The' --tokens 129 --formato $formato --hilos $Hilos --clave $clave 2>> (Join-Path $Salida 'generar.err')
        if ($LASTEXITCODE -ne 0) { throw "generar $formato fallo" }
        if ($nombre) { ($out | Select-Object -Last 1) | Set-Content -Encoding utf8 (Join-Path $Salida $nombre) }
    }
    Generar 'f32' $null   # calentamiento: carga el bloque en el nodo; no se registra
    for ($r = 1; $r -le $Repeticiones; $r++) {
        Generar 'f32' "c-f32-$r.json"
        Generar 'f16' "d-f16-$r.json"
    }
} finally {
    Stop-Process -Id $nodo.Id -Force -ErrorAction SilentlyContinue
}
'listo' | Set-Content (Join-Path $Salida 'FIN.txt')
