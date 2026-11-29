# T1.4: puerta 1 (ADR 0017). Qwen3-30B-A3B repartido entre la principal (bloque 0..=K sin cabeza) y MELINA (K+1..=Ultima).
# Por defecto: Q4_K_M, K=25, Ultima=47, prefijo 'qwen' (T1.4). Q5 (T1.5b): -Modelo ...Q5_K_M.gguf -K <K> -Prefijo qwen5.
#   -Fase preparar : corta los bloques, los copia a MELINA por el cable y verifica sha256 (idempotente).
#   -Fase medir    : M1 (MELINA sola, 4 y 6 hilos), repartido por Wi-Fi y por cable, tokens y desglose.
#   -Fase repartido: solo el repartido (reusa los crudos de M1 de una corrida anterior de -Fase medir).
# Lanzar con Start-Process (corrida larga). Crudos tal cual en docs/reportes/T1.4-crudos/. Cada paso escribe
# su salida al archivo en el momento. Las claves van a %TEMP%. Durante las mediciones no corre nada mas.
param(
    [ValidateSet('preparar', 'medir', 'repartido')][string]$Fase = 'medir',
    [string]$Dei = 'D:\dev\cargo-target\release\dei.exe',
    [string]$Modelo = 'D:\dev\modelos\Qwen3-30B-A3B-Q4_K_M.gguf',
    [string]$Bloques = 'D:\dev\modelos\bloques',
    [string]$Llave = 'C:\Users\Mateo\.ssh\dei_melina',
    [string]$IpCable = '169.254.12.28',
    [string]$IpWifi = '192.168.1.166',
    [int]$Repeticiones = 5,
    [int]$HilosPrincipal = 4,
    # Ultima capa del primer bloque (la principal corre 0..=K sin cabeza, MELINA K+1..=Ultima) y prefijo de los bloques.
    [int]$K = 25,
    [int]$Ultima = 47,
    [string]$Prefijo = 'qwen',
    # T1.4c: carpeta de crudos, --mmap para el nodo remoto, y M1 con dos caminos (llama-bench y dei) intercalados.
    [string]$Salida = 'D:\dev\dei\docs\reportes\T1.4-crudos',
    [switch]$MmapRemoto,
    [switch]$M1Doble,
    [int]$HilosM1 = 6,
    [int]$ParesM1 = 3,
    # T1.8: lista de pasadas del repartido, 'modo' o 'modo-pN' (modo = wifi|cable); vacia = solo M1. El orden es el dado.
    [string]$Modos = 'wifi,cable'
)
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force $Salida | Out-Null
$Remoto = 'C:\Users\dei\dei-nodo'
$RemotoFs = $Remoto.Replace('\', '/')
$Puerto = 47001
$NombreModelo = Split-Path $Modelo -Leaf
$K1 = $K + 1
$NombreSegundo = "$Prefijo-$K1-$Ultima.gguf"
$PrimerBloque = Join-Path $Bloques "$Prefijo-0-$K-sc.gguf"
$SegundoBloque = Join-Path $Bloques $NombreSegundo
$SshBase = @('-i', $Llave, '-o', 'BatchMode=yes', '-o', 'StrictHostKeyChecking=accept-new')
$Utf8 = New-Object Text.UTF8Encoding($false)

function Registrar($texto) {
    Add-Content -Path (Join-Path $Salida 'sesion.log') -Value ("{0} {1}" -f (Get-Date -Format 's'), $texto)
}
# Ejecuta un script PowerShell en MELINA (por la entrada estandar, sin BOM). Devuelve la salida.
function Ejecutar-Remoto([string]$ip, [string]$texto) {
    $f = Join-Path $env:TEMP 'dei-t14-remoto.ps1'
    $o = Join-Path $env:TEMP 'dei-t14-remoto.out'
    [IO.File]::WriteAllText($f, $texto, $Utf8)
    Start-Process -FilePath ssh.exe -ArgumentList ($SshBase + @("dei@$ip", 'powershell -NoProfile -Command -')) `
        -RedirectStandardInput $f -RedirectStandardOutput $o -RedirectStandardError "$o.err" -Wait -NoNewWindow
    return [IO.File]::ReadAllText($o)
}
$ScriptRam = @'
[void][Reflection.Assembly]::LoadWithPartialName("Microsoft.VisualBasic")
$ci = New-Object Microsoft.VisualBasic.Devices.ComputerInfo
"{0:N0}" -f $ci.AvailablePhysicalMemory
'@
function Ram-Libre-Principal {
    Add-Type -AssemblyName Microsoft.VisualBasic
    return [int64](New-Object Microsoft.VisualBasic.Devices.ComputerInfo).AvailablePhysicalMemory
}
function Ram-Libre-Melina {
    $t = (Ejecutar-Remoto $IpCable $ScriptRam).Trim() -replace '[^0-9]', ''
    return [int64]$t
}
function Instantanea-Ram($etiqueta) {
    $linea = '{0},{1},{2},{3}' -f (Get-Date -Format 's'), $etiqueta, (Ram-Libre-Principal), (Ram-Libre-Melina)
    Add-Content -Path (Join-Path $Salida 'ram.csv') -Value $linea
}
# T1.8: la principal tiene que tener >= 9,5 GB libres; si no, espera 2 min y mira de nuevo (max 3 veces) y lo anota.
function Esperar-Ram($etiqueta) {
    for ($i = 0; $i -lt 4; $i++) {
        $gb = (Ram-Libre-Principal) / 1GB
        Registrar ('RAM libre principal antes de {0}: {1:N2} GB (intento {2})' -f $etiqueta, $gb, $i)
        if ($gb -ge 9.5 -or $i -eq 3) { return }
        Start-Sleep -Seconds 120
    }
}
function Sha-Remoto([string]$archivo) {
    $t = Ejecutar-Remoto $IpCable "if (Test-Path '$Remoto\$archivo') { (Get-FileHash '$Remoto\$archivo' -Algorithm SHA256).Hash.ToLower() } else { 'no_existe' }"
    return $t.Trim()
}
function Copiar-A-Melina([string]$local) {
    $nombre = Split-Path $local -Leaf
    $esperado = (Get-FileHash $local -Algorithm SHA256).Hash.ToLower()
    if ((Sha-Remoto $nombre) -eq $esperado) { Registrar "$nombre ya estaba en MELINA con el sha256 correcto"; return }
    Registrar "copiando $nombre por el cable"
    & scp.exe @SshBase $local "dei@${IpCable}:$RemotoFs/$nombre"
    if ($LASTEXITCODE -ne 0) { throw "scp de $nombre fallo" }
    $real = Sha-Remoto $nombre
    if ($real -ne $esperado) { throw "sha256 de $nombre en MELINA: $real, esperado $esperado" }
    Registrar "$nombre copiado y verificado ($esperado)"
}

if ($Fase -eq 'preparar') {
    if (-not (Test-Path $PrimerBloque)) {
        & $Dei bloque cortar --modelo $Modelo --desde 0 --hasta $K --sin-cabeza --salida $PrimerBloque
    }
    if (-not (Test-Path $SegundoBloque)) {
        & $Dei bloque cortar --modelo $Modelo --desde $K1 --hasta $Ultima --salida $SegundoBloque
    }
    Instantanea-Ram 'preparar-inicio'
    Copiar-A-Melina $Dei
    Copiar-A-Melina $SegundoBloque
    Copiar-A-Melina $Modelo
    Instantanea-Ram 'preparar-fin'
    'listo' | Set-Content (Join-Path $Salida 'FIN-preparar.txt')
    return
}

# ---- medir ----
$ShaSegundo = (Get-FileHash $SegundoBloque -Algorithm SHA256).Hash.ToLower()
$Claves = Join-Path $env:TEMP 'dei-t14'
New-Item -ItemType Directory -Force $Claves | Out-Null
$RemotoDei = "$Remoto\dei.exe"
$RemotoModelo = "$Remoto\$NombreModelo"
Instantanea-Ram 'medir-inicio'

# Texto de un script remoto que lanza dei.exe con los argumentos dados (lista PowerShell ya escrita),
# stdout a <nombre>.json y stderr a <nombre>.err en la carpeta de MELINA (o a $errArchivo).
function Lanzar-Remoto([string]$nombre, [string]$args2, [string]$errArchivo = '') {
    if (-not $errArchivo) { $errArchivo = "$Remoto\$nombre.err" }
    return "Start-Process -FilePath '$RemotoDei' -ArgumentList @($args2) -RedirectStandardOutput '$Remoto\$nombre.json' -RedirectStandardError '$errArchivo' -Wait -NoNewWindow`n"
}
# Trae un archivo de MELINA tal cual.
function Traer([string]$remotoNombre, [string]$destino) {
    & scp.exe @SshBase "dei@${IpCable}:$RemotoFs/$remotoNombre" $destino
    if ($LASTEXITCODE -ne 0) { throw "scp de $remotoNombre fallo" }
}

# M1: MELINA sola, el modelo entero con mmap, mismo camino de codigo que el repartido (`bloque medir`
# con el mismo archivo como entero y como unico bloque). Un calentamiento y 5 repeticiones por dentro.
if ($Fase -eq 'repartido') {
    $mejor = [int](Get-Content (Join-Path $Salida 'M1\mejor-hilos.txt'))
    $Prompt = 'The three most important ideas in distributed computing are'
} elseif ($M1Doble) {
    # A = llama-bench, C = dei bloque medir --entero, intercalados A1 C1 A2 C2 ...; M1 = max de las medianas.
    $mejor = $HilosM1
    $d = Join-Path $Salida 'M1'
    New-Item -ItemType Directory -Force $d | Out-Null
    $llama = "$Remoto\bin\llama-bench.exe"
    for ($i = 1; $i -le $ParesM1; $i++) {
        Esperar-Ram "M1 par $i"
        Registrar "M1 par $i : A (llama-bench)"
        [void](Ejecutar-Remoto $IpCable "Start-Process -FilePath '$llama' -ArgumentList @('-m','$RemotoModelo','-p','64','-n','128','-r','1','-t','$HilosM1','-o','json') -RedirectStandardOutput '$Remoto\m1-A$i.json' -RedirectStandardError '$Remoto\m1-A$i.err' -Wait -NoNewWindow")
        Traer "m1-A$i.json" (Join-Path $d "A$i.json"); Traer "m1-A$i.err" (Join-Path $d "A$i.err")
        Registrar "M1 par $i : C (dei --entero)"
        [void](Ejecutar-Remoto $IpCable (Lanzar-Remoto "m1-C$i" "'bloque','medir','--entero','$RemotoModelo','--tokens','128','--repeticiones','1','--hilos','$HilosM1'"))
        Traer "m1-C$i.json" (Join-Path $d "C$i.json"); Traer "m1-C$i.err" (Join-Path $d "C$i.err")
        Instantanea-Ram "M1-par$i"
    }
    Registrar "M1: $ParesM1 pares hechos con $HilosM1 hilos"
    $mejor | Set-Content (Join-Path $d 'mejor-hilos.txt')
    $Prompt = 'The three most important ideas in distributed computing are'
    [void](Ejecutar-Remoto $IpCable (Lanzar-Remoto 'm1-ref' "'referencia','$RemotoModelo','--prompt','`"$Prompt`"','--tokens','32','--hilos','$mejor'"))
    Traer 'm1-ref.json' (Join-Path $Salida 'M1\referencia.json')
    Traer 'm1-ref.err' (Join-Path $Salida 'M1\referencia.err')
} else {
    $mejor = $null; $mejorTps = -1
    foreach ($h in 4, 6) {
        $d = Join-Path $Salida "M1\h$h"
        New-Item -ItemType Directory -Force $d | Out-Null
        Registrar "M1 con $h hilos"
        [void](Ejecutar-Remoto $IpCable (Lanzar-Remoto "m1-h$h" "'bloque','medir','--entero','$RemotoModelo','--bloques','$RemotoModelo','--tokens','128','--repeticiones','$Repeticiones','--hilos','$h'"))
        Traer "m1-h$h.json" (Join-Path $d 'bloque-medir.json')
        Traer "m1-h$h.err" (Join-Path $d 'bloque-medir.err')
        $j = Get-Content (Join-Path $d 'bloque-medir.json') -Raw | ConvertFrom-Json
        $s = @($j.tg_bloques_tps | Sort-Object)
        $mediana = $s[[int][math]::Floor($s.Count / 2)]
        Registrar "M1 h$h mediana tg bloques = $mediana"
        if ($mediana -gt $mejorTps) { $mejorTps = $mediana; $mejor = $h }
    }
    Instantanea-Ram 'M1-fin'
    Registrar "M1: mejor = $mejor hilos"
    $mejor | Set-Content (Join-Path $Salida 'M1\mejor-hilos.txt')
    # Tokens de M1: referencia greedy del modelo entero (32 tokens, prompt fijo) con los hilos del mejor.
    $Prompt = 'The three most important ideas in distributed computing are'
    [void](Ejecutar-Remoto $IpCable (Lanzar-Remoto 'm1-ref' "'referencia','$RemotoModelo','--prompt','`"$Prompt`"','--tokens','32','--hilos','$mejor'"))
    Traer 'm1-ref.json' (Join-Path $Salida 'M1\referencia.json')
    Traer 'm1-ref.err' (Join-Path $Salida 'M1\referencia.err')
}

# Repartido: un nodo nuevo por modo; el nodo vive dentro de una sesion SSH abierta (por el cable, inactiva
# durante la medicion) y deja su stderr (con los ms de calculo por paso) en un archivo de MELINA.
function Medir-Repartido([string]$modo, [string]$ipDatos) {
    $d = Join-Path $Salida $modo
    New-Item -ItemType Directory -Force $d | Out-Null
    Esperar-Ram "repartido $modo"
    Registrar "repartido $modo ($ipDatos)"
    $nodoErr = "nodo-$modo.err"
    $guion = Join-Path $env:TEMP "dei-t14-nodo-$modo.ps1"
    [IO.File]::WriteAllText($guion, (Lanzar-Remoto "nodo-$modo" "'nodo','--escuchar','/ip4/0.0.0.0/tcp/$Puerto','--clave','$Remoto\nodo.key','--hilos','$mejor'$(if ($MmapRemoto) { ",'--mmap'" })" "$Remoto\$nodoErr"), $Utf8)
    $ssh = Start-Process -FilePath ssh.exe -ArgumentList ($SshBase + @("dei@$IpCable", 'powershell -NoProfile -Command -')) `
        -RedirectStandardInput $guion -RedirectStandardOutput (Join-Path $d 'ssh-nodo.out') -RedirectStandardError (Join-Path $d 'ssh-nodo.err') -PassThru -WindowStyle Hidden
    try {
        $pid2 = $null
        for ($i = 0; $i -lt 40 -and -not $pid2; $i++) {
            Start-Sleep -Seconds 1
            $t = Ejecutar-Remoto $IpCable "if (Test-Path '$Remoto\$nodoErr') { Get-Content '$Remoto\$nodoErr' -Raw }"
            if ($t -match '/p2p/(\S{40,})') { $pid2 = $Matches[1] }
        }
        if (-not $pid2) { throw "el nodo ($modo) no dijo donde escucha" }
        $dir = "/ip4/$ipDatos/tcp/$Puerto/p2p/$pid2"
        $plan = Join-Path $d 'plan.toml'
        $m = $Modelo.Replace('\', '/'); $p0 = $PrimerBloque.Replace('\', '/')
        [IO.File]::WriteAllText($plan, "modelo = '$m'`n[primer_bloque]`nruta = '$p0'`nhasta = $K`n[[nodos]]`nmultiaddr = '$dir'`nruta = '$RemotoFs/$NombreSegundo'`ndesde = $K1`nhasta = $Ultima`nsha256 = '$ShaSegundo'`n", $Utf8)
        $clave = Join-Path $Claves "coord-$modo.key"
        function Generar($tokens, $prompt, $archivo) {
            $ErrorActionPreference = 'Continue'
            $errf = Join-Path $d 'generar.err'
            $o = Join-Path $d $archivo
            Start-Process -FilePath $Dei -ArgumentList @('red', 'generar', '--plan', $plan, '--prompt', "`"$prompt`"", '--tokens', $tokens, '--formato', 'f32', '--hilos', $HilosPrincipal, '--clave', $clave) `
                -RedirectStandardOutput $o -RedirectStandardError "$o.err" -Wait -NoNewWindow
            Get-Content "$o.err" | Add-Content $errf
            $ult = Get-Content $o | Select-Object -Last 1
            if (-not $ult -or -not $ult.StartsWith('{')) { throw "generar ($archivo) no dejo JSON; ver $o.err" }
        }
        # Muestreador (1 s, cada muestra al archivo en el momento) de RAM libre, fallos de pagina/s y paginas leidas/s
        # en las dos maquinas. CIM en vez de Get-Counter: no depende del idioma de los contadores.
        $mu = Join-Path $d 'ram-principal.csv'
        'hora,ram_libre_bytes,fallos_pagina_s,paginas_leidas_s' | Set-Content $mu
        $job = Start-Job -ScriptBlock {
            param($mu)
            while ($true) {
                $m = Get-CimInstance Win32_PerfFormattedData_PerfOS_Memory
                Add-Content -Path $mu -Value ('{0},{1},{2},{3}' -f (Get-Date -Format 'HH:mm:ss.fff'), ([int64]$m.AvailableBytes), $m.PageFaultsPersec, $m.PagesInputPersec)
                Start-Sleep -Seconds 1
            }
        } -ArgumentList $mu
        $muRemoto = "$Remoto\ram-melina-$modo.csv"; $parar = "$Remoto\parar-muestreo"
        # MELINA: Get-CimInstance devuelve 0 en esa sesion; se usan los contadores en espanol (la tilde va como [char]0xE1).
        $guionMu = @"
Remove-Item '$parar' -ErrorAction SilentlyContinue
'hora,ram_libre_bytes,fallos_pagina_s,paginas_leidas_s' | Set-Content '$muRemoto'
while (-not (Test-Path '$parar')) {
    `$a = [string][char]0xE1
    `$c = (Get-Counter '\Memoria\Bytes disponibles',('\Memoria\Errores de p' + `$a + 'gina/s'),('\Memoria\Lecturas de p' + `$a + 'ginas/s')).CounterSamples
    Add-Content -Path '$muRemoto' -Value ('{0},{1},{2},{3}' -f (Get-Date -Format 'HH:mm:ss.fff'), [int64](`$c | ? Path -like '*bytes disponibles').CookedValue, [int64](`$c | ? Path -like '*errores de p*gina/s').CookedValue, [int64](`$c | ? Path -like '*lecturas de p*ginas/s').CookedValue)
}
"@
        [IO.File]::WriteAllText((Join-Path $env:TEMP 'dei-t14-muestreo.ps1'), $guionMu, $Utf8)
        & scp.exe @SshBase (Join-Path $env:TEMP 'dei-t14-muestreo.ps1') "dei@${IpCable}:$RemotoFs/muestreo.ps1"
        # El muestreador vive dentro de una sesion SSH propia y abierta (lanzado desde una sesion corta lo mata el cierre).
        $guionLanza = Join-Path $env:TEMP "dei-t14-lanza-$modo.ps1"
        [IO.File]::WriteAllText($guionLanza, "& powershell -NoProfile -ExecutionPolicy Bypass -File '$Remoto\muestreo.ps1'`n", $Utf8)
        $sshMu = Start-Process -FilePath ssh.exe -ArgumentList ($SshBase + @("dei@$IpCable", 'powershell -NoProfile -Command -')) `
            -RedirectStandardInput $guionLanza -RedirectStandardOutput (Join-Path $d 'ssh-muestreo.out') -RedirectStandardError (Join-Path $d 'ssh-muestreo.err') -PassThru -WindowStyle Hidden
        Generar 129 'The' 'calentamiento.out.txt'     # carga el bloque en el nodo; no cuenta
        for ($r = 1; $r -le $Repeticiones; $r++) { Generar 129 'The' "rep-$r.out.txt" }
        Instantanea-Ram "$modo-tras-reps"
        # Tokens: prompt fijo, 32 tokens (no es una medicion de velocidad).
        Generar 32 $Prompt 'tokens32.out.txt'
        Instantanea-Ram "$modo-tras-tokens"
    } finally {
        if ($job) { Stop-Job $job; Remove-Job $job }
        [void](Ejecutar-Remoto $IpCable "New-Item -ItemType File -Force '$Remoto\parar-muestreo' | Out-Null")
        Start-Sleep -Seconds 3
        if ($sshMu) { Stop-Process -Id $sshMu.Id -Force -ErrorAction SilentlyContinue }
        try { Traer "ram-melina-$modo.csv" (Join-Path $d 'ram-melina.csv') } catch { Registrar "no se pudo traer ram-melina-$modo.csv" }
        Stop-Process -Id $ssh.Id -Force -ErrorAction SilentlyContinue
        [void](Ejecutar-Remoto $IpCable 'Get-Process dei -ErrorAction SilentlyContinue | Stop-Process -Force')
        Start-Sleep -Seconds 3
        Traer $nodoErr (Join-Path $d 'nodo.err')
    }
}
try {
    foreach ($m in ($Modos -split ',' | Where-Object { $_ })) {
        Medir-Repartido $m $(if ($m.StartsWith('wifi')) { $IpWifi } else { $IpCable })
    }
} finally {
    $quedan = Ejecutar-Remoto $IpCable 'Get-Process dei -ErrorAction SilentlyContinue | Measure-Object | Select-Object -ExpandProperty Count'
    Registrar "procesos dei que quedan en MELINA: $($quedan.Trim())"
    Instantanea-Ram 'medir-fin'
}
'listo' | Set-Content (Join-Path $Salida 'FIN.txt')
