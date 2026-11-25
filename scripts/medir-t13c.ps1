# T1.3c: caso (c) f32 de T1.3 (dos procesos por la red local), TCP_NODELAY por defecto.
#   -Mmap 1 = P0 (bloques con mmap, como T1.3b R1); 0 = P1 (bloques precargados en RAM).
#   -Hilos: hilos de llama.cpp en cada proceso.  -Etiqueta: P0, P1 (carpeta de crudos).
# Crudos tal cual en docs/reportes/T1.3c-crudos/<Etiqueta>/. Las claves van a %TEMP%. Sin otros procesos.
param(
    [Parameter(Mandatory)][string]$Etiqueta,
    [Parameter(Mandatory)][int]$Hilos,
    [Parameter(Mandatory)][int]$Mmap,
    [string]$Dei = 'D:\dev\cargo-target\release\dei.exe',
    [string]$Modelo = 'D:\dev\modelos\OLMoE-1B-7B-0924-Q4_K_M.gguf',
    [string]$Bloques = 'D:\dev\modelos\bloques',
    [int]$Repeticiones = 5
)
$ErrorActionPreference = 'Stop'
$Salida = "D:\dev\dei\docs\reportes\T1.3c-crudos\$Etiqueta"
New-Item -ItemType Directory -Force $Salida | Out-Null
$MmapArg = if ($Mmap -eq 1) { @('--mmap') } else { @() }
$Claves = Join-Path $env:TEMP "dei-t13c-$Etiqueta"
New-Item -ItemType Directory -Force $Claves | Out-Null
$sc = Join-Path $Bloques 'olmoe-0-7-sc.gguf'
$b2 = Join-Path $Bloques 'olmoe-8-15.gguf'
$sha = (Get-FileHash $b2 -Algorithm SHA256).Hash.ToLower()
$errNodo = Join-Path $Salida 'nodo.err'
$nodo = Start-Process -FilePath $Dei -ArgumentList (@('nodo', '--escuchar', '/ip4/127.0.0.1/tcp/0', '--clave', (Join-Path $Claves 'nodo.key'), '--hilos', $Hilos) + $MmapArg) -RedirectStandardError $errNodo -RedirectStandardOutput (Join-Path $Salida 'nodo.out') -PassThru -WindowStyle Hidden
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
    function Generar($nombre) {
        $ErrorActionPreference = 'Continue'
        $out = & $Dei red generar --plan $plan --prompt 'The' --tokens 129 --formato f32 --hilos $Hilos --clave $clave @MmapArg 2>> (Join-Path $Salida 'generar.err')
        if ($LASTEXITCODE -ne 0) { throw 'generar fallo' }
        if ($nombre) { ($out | Select-Object -Last 1) | Set-Content -Encoding utf8 (Join-Path $Salida $nombre) }
    }
    Generar $null   # calentamiento: carga el bloque en el nodo; no se registra
    for ($r = 1; $r -le $Repeticiones; $r++) { Generar "c-f32-$r.json" }
} finally {
    Stop-Process -Id $nodo.Id -Force -ErrorAction SilentlyContinue
}
'listo' | Set-Content (Join-Path $Salida 'FIN.txt')
