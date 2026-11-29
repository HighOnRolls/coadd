# T1.7: barrido de latencia artificial (ADR 0018). Qwen3-30B-A3B Q6_K repartido entre la principal (bloque 0..=K sin cabeza)
# y MELINA (K+1..=Ultima, nodo con --mmap), por cable. Cada configuracion L:V (ms) reinicia el nodo con
# --latencia-artificial-ms L --variacion-ms V (la demora es del nodo: suma un RTT de ~L al enlace coordinador-nodo).
# Por configuracion: un calentamiento (129 tokens, carga el bloque; no cuenta) y N repeticiones de tg 128 (129 tokens, 128 decodes).
# Crudos tal cual en docs/reportes/T1.7-crudos/L<L>-V<V>/; sesion.log y FIN.txt al terminar. Nada mas corre durante la sesion.
# Lanzar con Start-Process (corrida larga):
#   Start-Process powershell -ArgumentList '-NoProfile','-File','D:\dev\dei\scripts\sesion-t17.ps1'
# Prueba en seco con OLMoE, dos procesos locales y L = 0 y 50:
#   .\scripts\sesion-t17.ps1 -Local -Modelo D:\dev\modelos\OLMoE-1B-7B-0924-Q4_K_M.gguf -Prefijo olmoe -K 7 -Ultima 15 `
#       -Configs '0:0,50:0' -Repeticiones 1 -Salida $env:TEMP\t17-seco
param(
    [string]$Dei = 'D:\dev\cargo-target\release\dei.exe',
    [string]$Modelo = 'D:\dev\modelos\Qwen3-30B-A3B-Q6_K.gguf',
    [string]$Bloques = 'D:\dev\modelos\bloques',
    [string]$Llave = 'C:\Users\Mateo\.ssh\dei_melina',
    [string]$IpCable = '169.254.12.28',
    [int]$K = 17,
    [int]$Ultima = 47,
    [string]$Prefijo = 'qwen6',
    [string]$Configs = '0:0,20:0,50:0,100:0,200:0,50:20',
    [int]$Repeticiones = 3,
    [int]$HilosPrincipal = 4,
    [int]$HilosRemoto = 6,
    [string]$Salida = 'D:\dev\dei\docs\reportes\T1.7-crudos',
    # Prueba en seco: el nodo corre en esta maquina (127.0.0.1) en vez de MELINA.
    [switch]$Local
)
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force $Salida | Out-Null
$Remoto = 'C:\Users\dei\dei-nodo'
$RemotoFs = $Remoto.Replace('\', '/')
$Puerto = 47001
$K1 = $K + 1
$NombreSegundo = "$Prefijo-$K1-$Ultima.gguf"
$PrimerBloque = Join-Path $Bloques "$Prefijo-0-$K-sc.gguf"
$SegundoBloque = Join-Path $Bloques $NombreSegundo
$SshBase = @('-i', $Llave, '-o', 'BatchMode=yes', '-o', 'StrictHostKeyChecking=accept-new')
$Utf8 = New-Object Text.UTF8Encoding($false)
$Claves = Join-Path $env:TEMP 'dei-t17'
New-Item -ItemType Directory -Force $Claves | Out-Null
$Prompt = 'The three most important ideas in distributed computing are'
$Inv = [Globalization.CultureInfo]::InvariantCulture

function Registrar($texto) {
    Add-Content -Path (Join-Path $Salida 'sesion.log') -Value ("{0} {1}" -f (Get-Date -Format 's'), $texto)
}
function Ejecutar-Remoto([string]$texto) {
    $f = Join-Path $env:TEMP 'dei-t17-remoto.ps1'
    $o = Join-Path $env:TEMP 'dei-t17-remoto.out'
    [IO.File]::WriteAllText($f, $texto, $Utf8)
    Start-Process -FilePath ssh.exe -ArgumentList ($SshBase + @("dei@$IpCable", 'powershell -NoProfile -Command -')) `
        -RedirectStandardInput $f -RedirectStandardOutput $o -RedirectStandardError "$o.err" -Wait -NoNewWindow
    return [IO.File]::ReadAllText($o)
}
function Ram-Libre-Principal {
    Add-Type -AssemblyName Microsoft.VisualBasic
    return [int64](New-Object Microsoft.VisualBasic.Devices.ComputerInfo).AvailablePhysicalMemory
}
# La principal tiene que tener >= 9,5 GB libres; si no, espera 2 min y mira de nuevo (max 3 veces) y lo anota.
function Esperar-Ram($etiqueta) {
    for ($i = 0; $i -lt 4; $i++) {
        $gb = (Ram-Libre-Principal) / 1GB
        Registrar ('RAM libre principal antes de {0}: {1:N2} GB (intento {2})' -f $etiqueta, $gb, $i)
        if ($gb -ge 9.5 -or $i -eq 3 -or $Local) { return }
        Start-Sleep -Seconds 120
    }
}
function Sha-Remoto([string]$archivo) {
    return (Ejecutar-Remoto "if (Test-Path '$Remoto\$archivo') { (Get-FileHash '$Remoto\$archivo' -Algorithm SHA256).Hash.ToLower() } else { 'no_existe' }").Trim()
}
function Asegurar-En-Melina([string]$local) {
    $nombre = Split-Path $local -Leaf
    $esperado = (Get-FileHash $local -Algorithm SHA256).Hash.ToLower()
    if ((Sha-Remoto $nombre) -eq $esperado) { Registrar "$nombre ya estaba en MELINA con el sha256 correcto"; return }
    Registrar "copiando $nombre por el cable"
    & scp.exe @SshBase $local "dei@${IpCable}:$RemotoFs/$nombre"
    if ($LASTEXITCODE -ne 0) { throw "scp de $nombre fallo" }
    $real = Sha-Remoto $nombre
    if ($real -ne $esperado) { throw "sha256 de $nombre en MELINA: $real, esperado $esperado" }
}
# Numero con punto decimal sin importar la cultura (va a la linea de comandos del nodo y al nombre de la carpeta).
function Num([string]$texto) { return ([double]::Parse($texto, $Inv)).ToString($Inv) }

foreach ($f in @($Dei, $PrimerBloque, $SegundoBloque)) { if (-not (Test-Path $f)) { throw "falta $f" } }
$ShaSegundo = (Get-FileHash $SegundoBloque -Algorithm SHA256).Hash.ToLower()
if (-not $Local) {
    Asegurar-En-Melina $Dei
    Asegurar-En-Melina $SegundoBloque
}
$RemotoDei = "$Remoto\dei.exe"

# Un nodo nuevo por configuracion. Devuelve @{ Direccion; Detener }. Remoto: vive dentro de una sesion SSH abierta
# (por el cable) y deja su stderr (ms de calculo por paso) en un archivo de MELINA. Local: proceso propio.
function Iniciar-Nodo([string]$nombre, [string]$l, [string]$v, [string]$carpeta) {
    $host2 = if ($Local) { '127.0.0.1' } else { '0.0.0.0' }
    $args2 = @('nodo', '--escuchar', "/ip4/$host2/tcp/$Puerto", '--mmap',
        '--hilos', "$HilosRemoto", '--latencia-artificial-ms', $l, '--variacion-ms', $v)
    if ($Local) {
        $errf = Join-Path $carpeta 'nodo.err'
        $p = Start-Process -FilePath $Dei -ArgumentList ($args2 + @('--clave', (Join-Path $Claves 'nodo.key'))) `
            -RedirectStandardOutput (Join-Path $carpeta 'nodo.out') -RedirectStandardError $errf -PassThru -WindowStyle Hidden
        $lectura = { if (Test-Path $errf) { Get-Content $errf -Raw } }.GetNewClosure()
        $detener = { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue; Start-Sleep -Seconds 2 }.GetNewClosure()
        $ip = '127.0.0.1'
    } else {
        $nodoErr = "nodo-t17-$nombre.err"
        $lista = (($args2 + @('--clave', "$Remoto\nodo.key")) | ForEach-Object { "'$_'" }) -join ','
        $guion = Join-Path $env:TEMP "dei-t17-nodo-$nombre.ps1"
        [IO.File]::WriteAllText($guion, "Start-Process -FilePath '$RemotoDei' -ArgumentList @($lista) -RedirectStandardOutput '$Remoto\nodo-t17.out' -RedirectStandardError '$Remoto\$nodoErr' -Wait -NoNewWindow`n", $Utf8)
        $p = Start-Process -FilePath ssh.exe -ArgumentList ($SshBase + @("dei@$IpCable", 'powershell -NoProfile -Command -')) `
            -RedirectStandardInput $guion -RedirectStandardOutput (Join-Path $carpeta 'ssh-nodo.out') -RedirectStandardError (Join-Path $carpeta 'ssh-nodo.err') -PassThru -WindowStyle Hidden
        $lectura = { Ejecutar-Remoto "if (Test-Path '$Remoto\$nodoErr') { Get-Content '$Remoto\$nodoErr' -Raw }" }.GetNewClosure()
        $detener = {
            Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue
            [void](Ejecutar-Remoto 'Get-Process dei -ErrorAction SilentlyContinue | Stop-Process -Force')
            Start-Sleep -Seconds 3
            & scp.exe @SshBase "dei@${IpCable}:$RemotoFs/$nodoErr" (Join-Path $carpeta 'nodo.err')
        }.GetNewClosure()
        $ip = $IpCable
    }
    $peer = $null
    for ($i = 0; $i -lt 40 -and -not $peer; $i++) {
        Start-Sleep -Seconds 1
        if ((& $lectura) -match '/p2p/(\S{40,})') { $peer = $Matches[1] }
    }
    if (-not $peer) { & $detener; throw "el nodo ($nombre) no dijo donde escucha" }
    return @{ Direccion = "/ip4/$ip/tcp/$Puerto/p2p/$peer"; Detener = $detener }
}

function Medir-Config([string]$l, [string]$v) {
    $nombre = "L$l-V$v"
    $d = Join-Path $Salida $nombre
    New-Item -ItemType Directory -Force $d | Out-Null
    Esperar-Ram $nombre
    Registrar "configuracion $nombre"
    $nodo = Iniciar-Nodo $nombre $l $v $d
    try {
        $plan = Join-Path $d 'plan.toml'
        $m = $Modelo.Replace('\', '/'); $p0 = $PrimerBloque.Replace('\', '/')
        $rutaSegundo = if ($Local) { $SegundoBloque.Replace('\', '/') } else { "$RemotoFs/$NombreSegundo" }
        [IO.File]::WriteAllText($plan, "modelo = '$m'`n[primer_bloque]`nruta = '$p0'`nhasta = $K`n[[nodos]]`nmultiaddr = '$($nodo.Direccion)'`nruta = '$rutaSegundo'`ndesde = $K1`nhasta = $Ultima`nsha256 = '$ShaSegundo'`n", $Utf8)
        $clave = Join-Path $Claves "coord-$nombre.key"
        function Generar($tokens, $prompt, $archivo) {
            $ErrorActionPreference = 'Continue'
            $o = Join-Path $d $archivo
            Start-Process -FilePath $Dei -ArgumentList @('red', 'generar', '--plan', $plan, '--prompt', "`"$prompt`"", '--tokens', $tokens, '--formato', 'f32', '--hilos', $HilosPrincipal, '--clave', $clave) `
                -RedirectStandardOutput $o -RedirectStandardError "$o.err" -Wait -NoNewWindow
            $ult = Get-Content $o | Select-Object -Last 1
            if (-not $ult -or -not $ult.StartsWith('{')) { throw "generar ($archivo) no dejo JSON; ver $o.err" }
        }
        Generar 129 'The' 'calentamiento.out.txt'
        for ($r = 1; $r -le $Repeticiones; $r++) { Generar 129 'The' "rep-$r.out.txt" }
        Generar 32 $Prompt 'tokens32.out.txt'
    } finally {
        & $nodo.Detener
    }
}

try {
    foreach ($c in ($Configs -split ',' | Where-Object { $_ })) {
        $l, $v = $c -split ':'
        Medir-Config (Num $l) (Num $v)
    }
} finally {
    if (-not $Local) {
        $quedan = Ejecutar-Remoto 'Get-Process dei -ErrorAction SilentlyContinue | Measure-Object | Select-Object -ExpandProperty Count'
        Registrar "procesos dei que quedan en MELINA: $($quedan.Trim())"
    }
}
'listo' | Set-Content (Join-Path $Salida 'FIN.txt')
