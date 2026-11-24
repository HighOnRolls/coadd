# T0.8f: sesion unica de mediciones en dos maquinas (MELINA = Nodo, principal = Principal).
# Un comando por maquina, como administrador. Detalle y comandos exactos en docs/SESION-UNICA.md.
#   Nodo      : powershell -ExecutionPolicy Bypass -File C:\dei-nodo\sesion-unica.ps1 -Rol Nodo [-Preparar] [-Limpiar]
#   Principal : powershell -ExecutionPolicy Bypass -File D:\dev\dei\scripts\sesion-unica.ps1 -Rol Principal [-Preparar] [-Limpiar]
# -Seco: prueba corta (1 rep, -p 16 -n 8, ping 30 s, iperf3 5 s, OLMoE en vez de Qwen).
# -Desde <paso>: retoma desde ese paso (los anteriores se dan por hechos).
# La clave de dei-lector se lee de $env:DEI_CLAVE o se pide por consola (nunca va por parametro ni a disco).
# Solo ASCII a proposito (PowerShell 5.1 lee mal un .ps1 con acentos si no tiene BOM); los emojis se arman con codigos.
param(
    [Parameter(Mandatory = $true)][ValidateSet('Nodo', 'Principal')][string]$Rol,
    [string]$IpNodo = '192.168.1.166',
    [string]$IpPrincipal = '192.168.1.85',
    [int]$Puerto = 50052,
    [int]$Hilos = 0,
    [switch]$Seco,
    [string]$Desde = '',
    [switch]$Limpiar,
    [switch]$Preparar,
    # Solo con -Seco: sin administrador; salta firewall, powercfg, comparticiones y net use, y anota el comando que habria corrido.
    [switch]$SinAdmin,
    # Solo con -Seco: salta el paso extra de Qwen desde D: (tarda ~25 min y casi agota la RAM).
    [switch]$SinExtra,
    [string]$Raiz = '',
    [string]$UsuarioLector = '',
    [int]$TopeEsperaMin = 240
)
$ErrorActionPreference = 'Stop'
try { [Console]::OutputEncoding = [Text.Encoding]::UTF8 } catch {}
$OK = [string][char]0x2705; $NO = [string][char]0x274C; $AV = [string][char]0x26A0; $STOP = [char]::ConvertFromUtf32(0x1F6D1)
$es = [Globalization.CultureInfo]::GetCultureInfo('es-AR')

# ---------- constantes ----------
$QwenNombre = 'Qwen3-30B-A3B-Q4_K_M.gguf'
$QwenSha = '0d003f6662faee786ed5da3e31b29c978de5ae5d275c8794c606a7f3c01aa8f5'   # publicado por Hugging Face (T0.8b)
$OlmoeNombre = 'OLMoE-1B-7B-0924-Q4_K_M.gguf'
$OlmoeSha = 'e8c15d00c56c053c4de0154bd7102adc68d9f197890a9fd26cb1f60059ca458f'     # calculado en la principal el 2026-11-23
$BinPrincipal = 'D:/dev/llama-rpc/bin'
$ModPrincipal = 'D:/dev/modelos'
$CarpetaIntercambio = 'D:/dev/dei-resultados'
$NombreComparticion = 'dei-resultados'
$sub = if ($Seco) { 'seco' } else { 'real' }
if ($Hilos -le 0) { $Hilos = if ($Rol -eq 'Nodo') { 6 } else { 4 } }
if (-not $Raiz) { $Raiz = if ($Rol -eq 'Nodo') { if ($Seco) { 'D:/dei-seco' } else { 'C:/dei-nodo' } } else { 'D:/dev/dei/resultados' } }
$Raiz = $Raiz.Replace('\', '/').TrimEnd('/')
$DirRes = "$Raiz/res-$sub"                       # resultados locales de este rol
if ($Rol -eq 'Principal') { $DirRes = "$Raiz/sesion-$sub" }
$Intercambio = "//$IpPrincipal/$NombreComparticion/$sub"   # lo que ve el nodo
if ($Rol -eq 'Principal' -or $SinAdmin) { $Intercambio = "$CarpetaIntercambio/$sub" }  # la principal (y -SinAdmin, sin comparticion) lo ve como carpeta local
if ($SinAdmin -and -not $Seco) { Write-Host 'STOP: -SinAdmin solo se puede usar con -Seco.'; exit 6 }
if (-not $UsuarioLector) { $UsuarioLector = "$env:COMPUTERNAME\dei-lector"; if ($Rol -eq 'Nodo') { $UsuarioLector = 'DESKTOP-3HOB43F\dei-lector' } }
$CsvResumen = "$DirRes/resumen-$($Rol.ToLower()).csv"
$BinLocal = if ($Rol -eq 'Nodo') { "$Raiz/bin" } else { $BinPrincipal }
$ModLocalOlmoe = if ($Rol -eq 'Nodo') { "$Raiz/$OlmoeNombre" } else { "$ModPrincipal/$OlmoeNombre" }
$ModLocalQwen = if ($Rol -eq 'Nodo') { "$Raiz/$QwenNombre" } else { "$ModPrincipal/$QwenNombre" }
$Iperf = "$BinLocal/iperf3/iperf3.exe"
# iperf3 3.22.1 para Windows (ESnet, BSD-3), compilacion de ar51an/iperf3-win-builds, sin firma: se verifica antes de ejecutarlo.
$IperfSha = '5B41D8BCF410BCFBB1189806FAC6983118BA047F5149D6DBF423FF86AB591F1E'
$CygwinSha = 'ED9D5379061E5DE79C3375CC62246C2142EA1C97D94F4D16BFBEA6FB1B7FC889'
$Estado = "$Raiz/estado.json"

# parametros de medicion segun -Seco
$Rep = if ($Seco) { 1 } else { 5 }
$PP = if ($Seco) { 16 } else { 512 }; $TG = if ($Seco) { 8 } else { 128 }
$PP1 = if ($Seco) { 16 } else { 64 }; $TG1 = if ($Seco) { 8 } else { 32 }
$SegPing = if ($Seco) { 30 } else { 600 }   # ping caliente largo, solo, al final (T0.8g)
$SegIperf = if ($Seco) { 5 } else { 30 }
$Lotes = '1,2,3,4,5,8'

# ---------- utilidades ----------
function Ruta([string]$p) { $p.Replace('\', '/') }
function Win([string]$p) { $p.Replace('/', '\') }
function Admin-Accion([string]$comando, [scriptblock]$bloque) {
    if ($SinAdmin) {
        Write-Host "   [SinAdmin] omitido; habria corrido: $comando"
        Add-Content -Path "$DirRes/comandos-sinadmin.log" -Value "$((Get-Date).ToString('o')) [$Rol] $comando"
        return
    }
    & $bloque
}
function Iperf-Verificado {
    # No se ejecuta un iperf3 cuyo exe o DLL no coincida con los hashes registrados (THIRD_PARTY.md).
    $d = Split-Path $Iperf -Parent
    (Test-Path (Win $Iperf)) -and (Test-Path (Win "$d/cygwin1.dll")) -and ((Get-FileHash (Win $Iperf)).Hash -eq $IperfSha) -and ((Get-FileHash (Win "$d/cygwin1.dll")).Hash -eq $CygwinSha)
}
function Esc-Admin { ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator) }
function Mediana([double[]]$v) {
    $o = @($v | Sort-Object); $n = $o.Count
    if ($n -eq 0) { return $null }
    if ($n % 2) { $o[($n - 1) / 2] } else { ($o[$n / 2 - 1] + $o[$n / 2]) / 2 }
}
function Redondeo($x, [int]$d = 2) { if ($null -eq $x) { $null } else { [Math]::Round([double]$x, $d) } }
function Guardar-Json([string]$ruta, $ht) {
    # Solo hashtables con campos elegidos (numeros, texto, listas de numeros): nunca objetos de log.
    New-Item -ItemType Directory -Force (Split-Path $ruta -Parent) | Out-Null
    [IO.File]::WriteAllText($ruta, (($ht | ConvertTo-Json -Depth 6) -replace '\\\\', '/'), (New-Object Text.UTF8Encoding $false))
}
function Registrar([string]$id, [string]$nombre, [bool]$ok, [string]$valor, [string]$detalle = '', [string]$carga = '') {
    New-Item -ItemType Directory -Force $DirRes | Out-Null
    [pscustomobject]@{ t = (Get-Date).ToString('o'); id = $id; nombre = $nombre; ok = $ok; valor = $valor; detalle = $detalle; carga = $carga } |
        Export-Csv $CsvResumen -NoTypeInformation -Append -Encoding UTF8
    Write-Host "$(if ($ok) { $OK } else { $NO }) $id $nombre : $valor $detalle"
}
function Leer-Ac([string]$subgrupo, [string]$ajuste) {
    # powercfg sale localizado: el penultimo 0x... es el valor en corriente alterna.
    $v = [regex]::Matches((powercfg /query SCHEME_CURRENT $subgrupo $ajuste | Out-String), '0x[0-9a-fA-F]+')
    [Convert]::ToInt32($v[$v.Count - 2].Value, 16)
}

# ---------- carga de la PC (dos muestras separadas 3 s) ----------
function Medir-Carga {
    $n = [Environment]::ProcessorCount
    $propios = 'ggml-rpc-server', 'iperf3', 'llama-bench', '_Total', 'Idle'
    $null = Get-CimInstance Win32_PerfFormattedData_PerfOS_Processor -Filter "Name='_Total'"
    $null = Get-CimInstance Win32_PerfFormattedData_PerfProc_Process
    Start-Sleep -Seconds 3
    $total = (Get-CimInstance Win32_PerfFormattedData_PerfOS_Processor -Filter "Name='_Total'").PercentProcessorTime
    $grupos = Get-CimInstance Win32_PerfFormattedData_PerfProc_Process | Where-Object { $_.IDProcess -ne $PID } |
        Group-Object { $_.Name -replace '#\d+$', '' } |
        ForEach-Object { [pscustomobject]@{ nombre = $_.Name; pct = ($_.Group | Measure-Object PercentProcessorTime -Sum).Sum / $n } } |
        Where-Object { $propios -notcontains $_.nombre } | Sort-Object pct -Descending
    $top = $grupos | Select-Object -First 1
    $ext = ($null -ne $top -and $top.pct -gt 20)
    $r = [ordered]@{ cpu_total_pct = [int]$total; top_proceso = $top.nombre; top_pct = (Redondeo $top.pct 1); carga_externa = $ext }
    Write-Host "   carga antes de medir: CPU $([int]$total) %, mayor proceso ajeno: $($top.nombre) $(Redondeo $top.pct 1) %$(if ($ext) { "  $AV MARCADO: otro proceso pasa del 20 %" })"
    $r
}

# ---------- muestreador de disco + RAM (clases PerfRawData: no dependen del idioma de Windows) ----------
$script:prevDisco = @{}
function Leer-Disco {
    $raw = @(Get-CimInstance Win32_PerfRawData_PerfDisk_PhysicalDisk | Where-Object { $_.Name -ne '_Total' })
    $avail = (Get-CimInstance Win32_PerfRawData_PerfOS_Memory).AvailableMBytes
    foreach ($d in $raw) {
        $p = $script:prevDisco[$d.Name]
        $script:prevDisco[$d.Name] = $d
        if (-not $p) { continue }
        $dt = ([double]$d.Timestamp_Sys100NS - [double]$p.Timestamp_Sys100NS) / [double]$d.Frequency_Sys100NS
        if ($dt -le 0) { continue }
        $b = ([double]$d.DiskReadBytesPersec - [double]$p.DiskReadBytesPersec) / $dt
        $l = ([double]$d.DiskReadsPersec - [double]$p.DiskReadsPersec) / $dt
        [pscustomobject]@{
            t = (Get-Date).ToString('o'); disco = $d.Name; bytes_leidos_s = [int64]$b; lecturas_s = (Redondeo $l 1).ToString([Globalization.CultureInfo]::InvariantCulture)   # Export-Csv usaria la coma de es-AR y [double] la leeria como miles
            bytes_por_lectura = $(if ($l -gt 0) { [int64]($b / $l) } else { 0 }); cola = $d.CurrentDiskQueueLength; avail_mb = [int64]$avail
        }
    }
}

# ---------- lectura sin cache (solo para probar el muestreador) ----------
if (-not ('DeiLeer' -as [type])) {
    Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices; using System.Threading; using System.Diagnostics;
public static class DeiLeer {
    [DllImport("kernel32.dll", SetLastError=true, CharSet=CharSet.Unicode)] static extern IntPtr CreateFile(string n, uint a, uint s, IntPtr sec, uint d, uint f, IntPtr t);
    [DllImport("kernel32.dll", SetLastError=true)] static extern bool ReadFile(IntPtr h, IntPtr b, uint n, out uint r, IntPtr o);
    [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
    [DllImport("kernel32.dll")] static extern IntPtr VirtualAlloc(IntPtr a, UIntPtr s, uint t, uint p);
    public static long Leidos; public static double Seg; public static volatile bool Fin; public static int Error;
    public static void Iniciar(string ruta, long max, int bloque) {
        Leidos = 0; Seg = 0; Fin = false; Error = 0;
        var th = new Thread(() => {
            IntPtr h = CreateFile(ruta, 0x80000000, 1, IntPtr.Zero, 3, 0x20000000 | 0x08000000, IntPtr.Zero); // sin buffer del sistema
            if (h == (IntPtr)(-1)) { Error = Marshal.GetLastWin32Error(); Fin = true; return; }
            IntPtr buf = VirtualAlloc(IntPtr.Zero, (UIntPtr)(uint)bloque, 0x3000, 4);
            var sw = Stopwatch.StartNew(); uint r;
            while (Leidos < max && ReadFile(h, buf, (uint)bloque, out r, IntPtr.Zero) && r > 0) { Leidos += r; Seg = sw.Elapsed.TotalSeconds; }
            CloseHandle(h); Fin = true;
        });
        th.IsBackground = true; th.Start();
    }
}
'@
}

# El nombre de instancia de PhysicalDisk lista las letras del disco ('0 C: D:' en MELINA): hay que buscar la letra como palabra, no al final (T0.8h).
function Es-DiscoDe([string]$instancia, [string]$letra) { $instancia -match "(^|\s)$([regex]::Escape($letra))(\s|$)" }
function Probar-Muestreador([string]$archivo) {
    # 10 s de prueba antes de todo: una lectura sin cache de ~1 GB de $archivo; el muestreador tiene que verla en su columna.
    Write-Host "== prueba del muestreador (10 s) con lectura sin cache de $archivo"
    $letra = ([IO.Path]::GetPathRoot((Win $archivo))).Substring(0, 2)
    $null = Leer-Disco
    [DeiLeer]::Iniciar((Win $archivo), 1200MB, 1MB)
    $filas = @()
    for ($i = 0; $i -lt 10; $i++) { Start-Sleep -Seconds 1; $filas += @(Leer-Disco) }
    $lector = if ([DeiLeer]::Seg -gt 0) { [DeiLeer]::Leidos / [DeiLeer]::Seg } else { 0 }
    $mio = @($filas | Where-Object { (Es-DiscoDe $_.disco $letra) -and $_.bytes_leidos_s -gt 0 })
    $otro = @($filas | Where-Object { -not (Es-DiscoDe $_.disco $letra) -and $_.bytes_leidos_s -gt 0 })
    $problemas = @()
    if ([DeiLeer]::Error -ne 0) { $problemas += "no pude abrir el archivo (error $([DeiLeer]::Error))" }
    elseif ($mio.Count -lt 3) { $problemas += "solo $($mio.Count) muestras con lectura en el disco $letra" }
    else {
        # T0.8h: en un NVMe el lector termina en menos de 1 s y una sola muestra tiene casi todo: se compara el TOTAL (cada muestra cubre ~1 s) y la muestra mas cargada, no la mediana.
        $tot1 = ($mio | ForEach-Object { [double]$_.bytes_leidos_s } | Measure-Object -Sum).Sum
        $rel = if ([DeiLeer]::Leidos -gt 0) { $tot1 / [DeiLeer]::Leidos } else { 0 }
        if ($rel -lt 0.65 -or $rel -gt 1.35) { $problemas += "bytes totales del muestreador ($([int]($tot1/1MB)) MB) no coinciden con los leidos por el lector ($([int]([DeiLeer]::Leidos/1MB)) MB)" }
        $pico = $mio | Sort-Object { [double]$_.bytes_leidos_s } -Descending | Select-Object -First 1
        $lecs = [double]$pico.lecturas_s; $bpl = [double]$pico.bytes_por_lectura
        if ($lecs -le 0 -or $bpl -lt 4096 -or $bpl -gt 4MB) { $problemas += "lecturas/s=$lecs bytes/lectura=$bpl fuera de rango" }
    }
    $tot = (Get-CimInstance Win32_OperatingSystem).TotalVisibleMemorySize / 1024
    if (-not ($filas.Count -gt 0 -and $filas[-1].avail_mb -gt 0 -and $filas[-1].avail_mb -lt $tot)) { $problemas += 'avail_mb fuera de rango' }
    # Ruido de fondo en el otro disco es normal; columnas cruzadas serian lecturas del otro disco del mismo orden que las del lector.
    if ($otro.Count -gt 0 -and $mio.Count -gt 0) {
        $mo = Mediana @($otro | ForEach-Object { [double]$_.bytes_leidos_s }); $mm = Mediana @($mio | ForEach-Object { [double]$_.bytes_leidos_s })
        if ($mo -gt 0.5 * $mm) { $problemas += "el otro disco lee $([int]($mo/1MB)) MB/s, comparable con el lector (columnas cruzadas?)" }
    }
    $detalle = "lector $([int]($lector/1MB)) MB/s; muestreador disco ${letra}: total $(if ($mio.Count) { [int](($mio | ForEach-Object { [double]$_.bytes_leidos_s } | Measure-Object -Sum).Sum/1MB) } else { 0 }) MB leidos (lector $([int]([DeiLeer]::Leidos/1MB)) MB), pico $(if ($mio.Count) { [int](($mio | ForEach-Object { [double]$_.bytes_leidos_s } | Measure-Object -Maximum).Maximum/1MB) } else { 0 }) MB/s; avail_mb $($filas[-1].avail_mb)"
    $filas | Export-Csv "$DirRes/prueba-muestreador.csv" -NoTypeInformation -Append -Encoding UTF8
    Registrar 'muestreador' 'prueba del muestreador 10 s' ($problemas.Count -eq 0) $detalle ($problemas -join '; ')
    return ($problemas.Count -eq 0)
}

# ---------- llama-bench con muestreador ----------
function Invoke-Bench([string]$tag, [string[]]$argumentos, [switch]$Muestreo, [string]$Marcador = '', [string]$Exe = '') {
    if (-not $Exe) { $Exe = "$BinLocal/llama-bench.exe" }
    $json = "$DirRes/$tag-bench.json"; $err = "$DirRes/$tag.err"; $csv = "$DirRes/$tag-disco.csv"
    New-Item -ItemType Directory -Force $DirRes | Out-Null
    Remove-Item $json, $err, $csv -ErrorAction SilentlyContinue
    Write-Host "-- $tag : $(Split-Path $Exe -Leaf) $($argumentos -join ' ')"
    $carga = Medir-Carga
    $a = ($argumentos + @('-o', 'json', '-oe', 'jsonl')) -join ' '
    $p = Start-Process $Exe -ArgumentList $a -PassThru -NoNewWindow -RedirectStandardOutput $json -RedirectStandardError $err
    $null = $p.Handle   # sin esto ExitCode queda vacio con -NoNewWindow
    $fase = if ($Marcador) { 'carga' } else { 'medicion' }
    $t0 = Get-Date; $tMed = $null
    if ($Muestreo) {
        $null = Leer-Disco
        while (-not $p.HasExited) {
            Start-Sleep -Seconds 1
            $filas = @(Get-Content $err -ErrorAction SilentlyContinue | Where-Object { $_ -like '{*' }).Count
            if ($fase -eq 'carga' -and (Select-String -Path $err -Pattern $Marcador -Quiet -ErrorAction SilentlyContinue)) { $fase = 'medicion'; $tMed = Get-Date }
            foreach ($r in @(Leer-Disco)) {
                $r | Add-Member fase $fase; $r | Add-Member filas_stderr $filas; $r | Add-Member tag $tag
                $r | Export-Csv $csv -NoTypeInformation -Append -Encoding UTF8   # una linea por muestra, al momento
            }
        }
    }
    $p.WaitForExit()
    [pscustomobject]@{ codigo = $p.ExitCode; json = $json; err = $err; csv = $csv; carga = $carga; segundos = ((Get-Date) - $t0).TotalSeconds; t_medicion = $tMed }
}

function Resumir-Json([string]$json) {
    if (-not (Test-Path $json) -or (Get-Item $json).Length -lt 10) { return @() }
    foreach ($f in (Get-Content $json -Raw | ConvertFrom-Json)) {
        [pscustomobject]@{ pp = [int]$f.n_prompt; tg = [int]$f.n_gen; d = [int]$f.n_depth; avg = [double]$f.avg_ts; sd = [double]$f.stddev_ts
            muestras = @($f.samples_ts | ForEach-Object { [double]$_ }); mediana = (Mediana @($f.samples_ts | ForEach-Object { [double]$_ })) }
    }
}

function Leer-Reparto([string]$err) {
    # Del log de -v: "load_tensors: layer  8 assigned to device RPC0".
    $loc = @(); $rem = @()
    foreach ($m in (Select-String -Path $err -Pattern 'layer\s+(\d+) assigned to device (\S+?),' -ErrorAction SilentlyContinue)) {
        $i = [int]$m.Matches[0].Groups[1].Value
        if ($m.Matches[0].Groups[2].Value -like 'RPC*') { $rem += $i } else { $loc += $i }
    }
    $rango = { param($l) if ($l.Count -eq 0) { 'ninguna' } else { "$($l[0])-$($l[-1]) ($($l.Count))" } }
    [ordered]@{ locales = @($loc); remotas = @($rem); texto = "locales $(& $rango $loc); remotas $(& $rango $rem)"; verificable = (($loc.Count + $rem.Count) -gt 0) }
}

# Acepta la coma decimal de es-AR (CSV viejos) y el punto de los nuevos; [double]"273,7" daria 2737.
function Num([string]$s) { [double]::Parse($s.Replace(',', '.'), [Globalization.CultureInfo]::InvariantCulture) }

# Cifras de la fase de generacion del muestreador (columna fase = medicion) para un disco; lo usa el paso extra.
function Resumir-Extra([string]$csv, [string]$disco = '* D:') {
    $d = @(Import-Csv $csv | Where-Object { $_.disco -like $disco -and $_.fase -eq 'medicion' })
    if ($d.Count -eq 0) { return $null }
    $lec = @($d | ForEach-Object { Num $_.lecturas_s })
    $bpl = @($d | Where-Object { (Num $_.lecturas_s) -gt 0 } | ForEach-Object { Num $_.bytes_por_lectura })   # bytes/lectura no esta definido con 0 lecturas
    [ordered]@{
        muestras_generacion = $d.Count; muestras_con_lecturas = $bpl.Count
        lecturas_s_mediana = (Redondeo (Mediana $lec) 1); lecturas_s_max = (Redondeo ($lec | Measure-Object -Maximum).Maximum 1); lecturas_s_min = (Redondeo ($lec | Measure-Object -Minimum).Minimum 1)
        kb_por_lectura_mediana = (Redondeo ((Mediana $bpl) / 1KB) 1)
        mb_leidos_s_mediana = (Redondeo ((Mediana @($d | ForEach-Object { Num $_.bytes_leidos_s })) / 1MB) 1)
    }
}

# Adaptador cableado con enlace activo e IPv4. En un cable directo sin DHCP Windows asigna 169.254.x.x (APIPA).
function Detectar-Cable {
    foreach ($c in @(Get-NetAdapter -Physical -ErrorAction SilentlyContinue | Where-Object { $_.Status -eq 'Up' -and $_.PhysicalMediaType -eq '802.3' })) {
        $ip = Get-NetIPAddress -InterfaceIndex $c.ifIndex -AddressFamily IPv4 -ErrorAction SilentlyContinue | Select-Object -First 1
        if ($ip) { return [ordered]@{ nombre = "$($c.Name)"; ip = "$($ip.IPAddress)"; apipa = ($ip.IPAddress -like '169.254.*') } }
    }
    $null
}

# El cable directo (APIPA) queda en perfil Publico: las reglas DEI-* de solo Privado no aplican ahi. Estas valen para
# Publico y Privado pero solo desde la IP 169.254 de la otra maquina. Los nombres empiezan con DEI-: la limpieza las borra.
function Reglas-Cable([string]$ipOtra) {
    foreach ($r in @(@{ n = 'DEI-rpc-in-cable'; p = 'TCP'; lp = "$Puerto" }, @{ n = 'DEI-iperf-in-cable'; p = 'TCP'; lp = '5201' }, @{ n = 'DEI-ping-in-cable'; p = 'ICMPv4'; lp = $null })) {
        $a = @{ Name = $r.n; DisplayName = $r.n; Direction = 'Inbound'; Action = 'Allow'; Protocol = $r.p; Profile = @('Public', 'Private'); RemoteAddress = $ipOtra }
        if ($r.lp) { $a.LocalPort = $r.lp } else { $a.IcmpType = 8 }
        $txt = "New-NetFirewallRule -Name $($r.n) -Direction Inbound -Action Allow -Protocol $($r.p) $(if ($r.lp) { "-LocalPort $($r.lp)" } else { '-IcmpType 8' }) -Profile Public,Private -RemoteAddress $ipOtra"
        Admin-Accion $txt { Get-NetFirewallRule -Name $r.n -ErrorAction SilentlyContinue | Remove-NetFirewallRule; New-NetFirewallRule @a | Out-Null }
    }
}

# ---------- carpeta de intercambio ----------
function Conectar-Lector([string[]]$compartidas) {
    if ($SinAdmin) { foreach ($c in $compartidas) { Admin-Accion "net use \\$IpPrincipal\$c /user:$UsuarioLector <clave de DEI_CLAVE>" {} }; return }
    $clave = $env:DEI_CLAVE
    if (-not $clave) {
        if (-not [Environment]::UserInteractive) { throw 'Falta $env:DEI_CLAVE (clave de dei-lector) y esta sesion no es interactiva.' }
        $s = Read-Host "Clave de $UsuarioLector" -AsSecureString
        $clave = [Runtime.InteropServices.Marshal]::PtrToStringAuto([Runtime.InteropServices.Marshal]::SecureStringToBSTR($s))
    }
    foreach ($c in $compartidas) {
        $unc = "\\$IpPrincipal\$c"
        $null = cmd /c "net use $unc /user:$UsuarioLector `"$clave`" 2>&1"
        if ($LASTEXITCODE -ne 0) {
            $null = cmd /c "net use $unc 2>&1"   # puede estar ya conectada con esa cuenta
            if ($LASTEXITCODE -ne 0) { throw "No se pudo conectar $unc como $UsuarioLector (net use fallo)." }
        }
    }
}
function Hash([string]$f) { (Get-FileHash (Win $f) -Algorithm SHA256).Hash }

# El nodo entrega cada archivo apenas esta listo y reescribe el manifiesto (SHA256  nombre).
function Entregar([string[]]$archivos) {
    if ($Rol -ne 'Nodo') { return }
    try {
        New-Item -ItemType Directory -Force (Win $Intercambio) | Out-Null
        $man = "$Intercambio/manifiesto-nodo.txt"
        $lineas = @{}
        if (Test-Path (Win $man)) { foreach ($l in Get-Content (Win $man)) { if ($l -match '^([0-9A-F]{64})\s+(.+)$') { $lineas[$Matches[2]] = $Matches[1] } } }
        foreach ($a in $archivos) {
            if (-not (Test-Path $a)) { continue }
            $nombre = Split-Path $a -Leaf
            try {
                # Copia que tolera un archivo todavia abierto por otro proceso (logs de rpc-server/iperf3); el hash es de lo entregado.
                $in = [IO.File]::Open((Win $a), 'Open', 'Read', 'ReadWrite')
                try { $out = [IO.File]::Create((Win "$Intercambio/$nombre")); try { $in.CopyTo($out) } finally { $out.Dispose() } } finally { $in.Dispose() }
                $lineas[$nombre] = Hash "$Intercambio/$nombre"
            } catch { $script:entregaOk = $false; Write-Host "$AV no pude entregar ${nombre}: $($_.Exception.Message)" }   # un archivo malo no frena a los demas
        }
        [IO.File]::WriteAllLines((Win $man), @($lineas.Keys | Sort-Object | ForEach-Object { "$($lineas[$_])  $_" }), (New-Object Text.UTF8Encoding $false))
    } catch { $script:entregaOk = $false; Write-Host "$AV no pude entregar a $Intercambio : $($_.Exception.Message) (los archivos quedan en $DirRes)" }
}
function Verificar-Archivo([string]$nombre) {
    # Rol Principal: ningun archivo del nodo se usa sin que coincida su SHA256 con el manifiesto.
    $man = "$Intercambio/manifiesto-nodo.txt"; $f = "$Intercambio/$nombre"
    if (-not (Test-Path (Win $man)) -or -not (Test-Path (Win $f))) { return $false }
    foreach ($l in Get-Content (Win $man)) { if ($l -match '^([0-9A-F]{64})\s+(.+)$' -and $Matches[2] -eq $nombre) { return ((Hash $f) -eq $Matches[1]) } }
    $false
}

# ---------- limpieza (idempotente) ----------
function Limpiar-Todo([bool]$borrarRaiz) {
    Write-Host "== limpieza ($Rol)"
    foreach ($n in 'ggml-rpc-server', 'iperf3') { Get-Process $n -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue }
    Get-Job -ErrorAction SilentlyContinue | Where-Object { $_.Name -like 'dei-*' } | ForEach-Object { Stop-Job $_ -ErrorAction SilentlyContinue; Remove-Job $_ -Force -ErrorAction SilentlyContinue }
    Start-Sleep -Seconds 1
    Admin-Accion "Get-NetFirewallRule -Name 'DEI-*' | Remove-NetFirewallRule" { Get-NetFirewallRule -Name 'DEI-*' -ErrorAction SilentlyContinue | Remove-NetFirewallRule }
    $e = $null; if (Test-Path $Estado) { $e = Get-Content $Estado -Raw | ConvertFrom-Json }
    if ($null -ne $e -and $null -ne $e.suspension_ac_s) { $min = [int]($e.suspension_ac_s / 60); Admin-Accion "powercfg /change standby-timeout-ac $min" { powercfg /change standby-timeout-ac $min } }
    elseif ((Leer-Ac SUB_SLEEP STANDBYIDLE) -eq 0 -and $Rol -eq 'Nodo') { Admin-Accion 'powercfg /change standby-timeout-ac 60   (estaba en 0 y no hay estado.json)' { powercfg /change standby-timeout-ac 60 } }
    if ($Rol -eq 'Nodo') { foreach ($c in 'dei-bin', 'dei-modelos', $NombreComparticion) { Admin-Accion "net use \\$IpPrincipal\$c /delete /y" { $null = cmd /c "net use \\$IpPrincipal\$c /delete /y 2>&1" } } }
    $cache = Join-Path $env:LOCALAPPDATA 'llama.cpp\rpc'
    if ($Rol -eq 'Nodo' -and (Test-Path $cache) -and ($null -ne $e) -and ($e.cache_rpc_preexistente -eq $false)) { Remove-Item $cache -Recurse -Force; Write-Host "   cache de rpc-server borrada: $cache"; $padre = Split-Path $cache -Parent; if (-not (Get-ChildItem $padre -Force -ErrorAction SilentlyContinue)) { Remove-Item $padre -Force } }
    if ($borrarRaiz -and $Rol -eq 'Nodo' -and (Test-Path (Win $Raiz))) {
        $entregado = Test-Path "$DirRes/entregado.flag"
        if (-not $entregado -and (Test-Path $DirRes)) { Write-Host "$AV resultados sin entregar en ${DirRes}: se conserva esa carpeta (corre -Limpiar de nuevo cuando la principal los tenga)" }
        Set-Location C:\
        foreach ($i in Get-ChildItem (Win $Raiz) -Force -ErrorAction SilentlyContinue) {
            if (-not $entregado -and $i.FullName -eq (Win $DirRes)) { continue }
            try { Remove-Item $i.FullName -Recurse -Force -ErrorAction Stop } catch { Write-Host "$AV no pude borrar $($i.FullName): $($_.Exception.Message)" }
        }
        if (-not (Get-ChildItem (Win $Raiz) -Force -ErrorAction SilentlyContinue)) { Remove-Item (Win $Raiz) -Force }
    }
    Write-Host "   reglas DEI-*: $(@(Get-NetFirewallRule -Name 'DEI-*' -ErrorAction SilentlyContinue).Count); suspension AC: $(Leer-Ac SUB_SLEEP STANDBYIDLE) s; rpc-server: $(@(Get-Process ggml-rpc-server -ErrorAction SilentlyContinue).Count); iperf3: $(@(Get-Process iperf3 -ErrorAction SilentlyContinue).Count); carpeta ${Raiz}: $(if (Test-Path (Win $Raiz)) { 'existe' } else { 'no existe' })"
}

# ---------- arranque ----------
"sesion-unica.ps1 SHA-256 $((Get-FileHash $PSCommandPath -Algorithm SHA256).Hash.Substring(0, 16)) | Rol $Rol | $(if ($Seco) { 'SECO' } else { 'REAL' }) | IpNodo $IpNodo | IpPrincipal $IpPrincipal"
if ($SinAdmin) { "$AV -SinAdmin: se saltean firewall, powercfg, comparticiones y net use (el comando exacto queda en $DirRes/comandos-sinadmin.log)" }
elseif (-not (Esc-Admin)) { "$STOP Hace falta PowerShell como administrador (clic derecho > Ejecutar como administrador). Reglas de firewall, energia y comparticiones lo exigen."; exit 2 }
New-Item -ItemType Directory -Force $DirRes | Out-Null

if ($Limpiar) { Limpiar-Todo $true; return }

# ======================= PREPARAR =======================
if ($Preparar -and $Rol -eq 'Principal') {
    New-Item -ItemType Directory -Force (Win $CarpetaIntercambio) | Out-Null
    $existe = Get-SmbShare -Name $NombreComparticion -ErrorAction SilentlyContinue
    if (-not $existe) { Admin-Accion "New-SmbShare -Name $NombreComparticion -Path $CarpetaIntercambio -ChangeAccess $env:COMPUTERNAME\dei-lector" { New-SmbShare -Name $NombreComparticion -Path (Win $CarpetaIntercambio) -ChangeAccess "$env:COMPUTERNAME\dei-lector" | Out-Null; "comparticion $NombreComparticion creada (escritura solo para dei-lector)" } }
    else { "comparticion $NombreComparticion ya existe: $(( Get-SmbShareAccess -Name $NombreComparticion | ForEach-Object { "$($_.AccountName)=$($_.AccessRight)" }) -join ', ')" }
    Admin-Accion "icacls $CarpetaIntercambio /grant dei-lector:(OI)(CI)M" { icacls (Win $CarpetaIntercambio) /grant "dei-lector:(OI)(CI)M" | Out-Null }
    foreach ($f in "$BinPrincipal/ggml-rpc-server.exe", "$BinPrincipal/llama-bench.exe", "$ModPrincipal/$OlmoeNombre", "$ModPrincipal/$QwenNombre") {
        "$(if (Test-Path $f) { $OK } else { $NO }) $f"
    }
    "$(if (Iperf-Verificado) { $OK } else { $NO }) iperf3 con los SHA256 registrados ($Iperf)"
    Copy-Item $PSCommandPath (Win "$BinPrincipal/sesion-unica.ps1") -Force; "script copiado a $BinPrincipal/sesion-unica.ps1 (lo ve MELINA por dei-bin)"
    return
}
if ($Preparar -and $Rol -eq 'Nodo') {
    # En -Seco el destino es D:, pero el chequeo de 28 GB se hace sobre C: (el destino real de MELINA) y no bloquea.
    $letra = if ($Seco) { 'C:' } else { $Raiz.Substring(0, 2) }
    $libre = [Math]::Round((Get-PSDrive $letra.Substring(0, 1)).Free / 1GB, 1)
    if ($libre -lt 28) {
        if ($Seco) { "$STOP Solo hay $libre GB libres en ${letra}: hacen falta 28 GB. (En -Seco no bloquea; en la sesion real se detendria aca.)" }
        else { "$STOP Solo hay $libre GB libres en ${letra}: hacen falta 28 GB. No se copia nada."; exit 3 }
    } else { "$OK ${letra}: $libre GB libres (hacen falta 28 GB)" }
    Conectar-Lector @('dei-bin', 'dei-modelos')
    New-Item -ItemType Directory -Force (Win $Raiz) | Out-Null
    $copias = @()
    $sw = [Diagnostics.Stopwatch]::StartNew()
    # -SinAdmin: las carpetas compartidas se reemplazan por las rutas locales de la principal (mismo PC).
    $origenBin = if ($SinAdmin) { Win $BinPrincipal } else { "\\$IpPrincipal\dei-bin" }
    $origenMod = if ($SinAdmin) { Win $ModPrincipal } else { "\\$IpPrincipal\dei-modelos" }
    robocopy $origenBin (Win "$Raiz/bin") /E /R:2 /W:2 /NP /NFL /NDL /NJH /NJS | Out-Null
    $bytesBin = (Get-ChildItem (Win "$Raiz/bin") -Recurse -File | Measure-Object Length -Sum).Sum
    $copias += [ordered]@{ archivo = 'bin'; mb = (Redondeo ($bytesBin / 1MB) 1); seg = (Redondeo $sw.Elapsed.TotalSeconds 1); mb_s = (Redondeo ($bytesBin / 1MB / $sw.Elapsed.TotalSeconds) 1) }
    $fallos = @()
    foreach ($f in Get-ChildItem $origenBin -Recurse -File) {
        $rel = $f.FullName.Substring($origenBin.Length)
        $dest = (Win "$Raiz/bin") + $rel
        if (-not (Test-Path $dest) -or (Get-FileHash $dest).Hash -ne (Get-FileHash $f.FullName).Hash) { $fallos += $rel }
    }
    $lista = @(, @($OlmoeNombre, $OlmoeSha))
    if (-not $Seco) { $lista += , @($QwenNombre, $QwenSha) }
    foreach ($m in $lista) {
        $dest = Win "$Raiz/$($m[0])"; $src = "$origenMod\$($m[0])"
        $tam = (Get-Item $src).Length
        if ((Test-Path $dest) -and (Get-Item $dest).Length -eq $tam) { "   $($m[0]) ya esta copiado; solo se verifica" }
        else {
            $sw.Restart(); Copy-Item $src $dest -Force; $s = $sw.Elapsed.TotalSeconds
            $copias += [ordered]@{ archivo = $m[0]; mb = (Redondeo ($tam / 1MB) 1); seg = (Redondeo $s 1); mb_s = (Redondeo ($tam / 1MB / $s) 1) }
            "   $($m[0]): $(Redondeo ($tam / 1MB) 0) MB en $(Redondeo $s 0) s = $(Redondeo ($tam / 1MB / $s) 1) MB/s sostenidos"
        }
        $h = Hash $dest
        if ($h -ne $m[1]) { $fallos += "$($m[0]) SHA256 $h (esperado $($m[1]))" } else { "   $OK SHA256 de $($m[0]) coincide" }
    }
    if (-not (Iperf-Verificado)) { $fallos += 'iperf3 copiado no coincide con los SHA256 registrados (o falta)' }
    Guardar-Json "$Raiz/preparacion.json" ([ordered]@{ fecha = (Get-Date).ToString('o'); equipo = $env:COMPUTERNAME; libre_gb = $libre; seco = [bool]$Seco; copias = $copias; fallos_verificacion = $fallos })
    if ($fallos.Count) { "$NO verificacion con fallos: $($fallos -join ' | ')"; exit 4 }
    "$OK preparacion lista en $Raiz (detalle de MB/s en $Raiz/preparacion.json)"
    return
}

# ======================= pasos =======================
$pasos = if ($Rol -eq 'Nodo') { @('m8', 'm1', 'm7', 'qwen', 'red', 'servidor', 'espera', 'limpieza') } else { @('lote512', 'esperarpc', 'ping200', 'calentamiento', 'm3', 'm3p', 'm4', 'm2', 'm5', 'm9', 'extra', 'pinglargo', 'fin') }
if ($Desde -and ($pasos -notcontains $Desde)) { "$STOP -Desde '$Desde' no existe para el rol $Rol. Pasos: $($pasos -join ', ')"; exit 5 }
function Debe([string]$id) { if (-not $Desde) { return $true }; [array]::IndexOf($pasos, $id) -ge [array]::IndexOf($pasos, $Desde) }
function Paso([string]$id, [scriptblock]$cuerpo) {
    # Write-Host y no salida suelta: tras Ctrl+C la tuberia queda detenida y escribirle un objeto lanza PipelineStoppedException,
    # lo que abortaba el finally (la limpieza) sin dejar rastro. Vale para todo lo que corre en esa ruta.
    if (-not (Debe $id)) { Write-Host "-- paso $id omitido por -Desde $Desde"; return }
    Write-Host "== paso $id  $(Get-Date -Format 'HH:mm:ss')"
    try { & $cuerpo } catch { Registrar $id $id $false '' "fallo: $($_.Exception.Message) (sigo con el siguiente)" }
}

$estimado = if ($Rol -eq 'Nodo') { 'M8 1 min; M1 Qwen local 15-25 min; M7 4 min; servidor y espera hasta el fin de la principal' } else { 'lote512 4 min; espera del nodo (hasta 90 min); ping200 1 min; M3 4 min; M3p 4 min; M4 4 min; M2 20-30 min; M5 4 min; M9 25 min si hay cable; ping largo 10 min' }
if ($Seco) { $estimado = if ($Rol -eq 'Nodo') { 'SECO: 10-15 min en total' } else { 'SECO: 10-15 min en total' } }
"Tiempo estimado ($Rol): $estimado"
$script:inicio = Get-Date

# ======================= NODO =======================
function Estado-Guardar {
    $cache = Join-Path $env:LOCALAPPDATA 'llama.cpp\rpc'
    if (Test-Path $Estado) { return }   # el original nunca se pisa
    New-Item -ItemType Directory -Force (Win $Raiz) | Out-Null
    Guardar-Json $Estado ([ordered]@{ suspension_ac_s = (Leer-Ac SUB_SLEEP STANDBYIDLE); cache_rpc_preexistente = [bool](Test-Path $cache) })
}

function Rol-Nodo {
    Conectar-Lector @($NombreComparticion)
    if (-not (Test-Path (Win "$BinLocal/llama-bench.exe"))) { throw "Falta ${BinLocal}: corre primero -Preparar." }
    Estado-Guardar
    # corrida nueva: nada de la anterior (manifiesto, banderas) puede pasar por valido
    if (-not $Desde -or $Desde -eq 'm8') { Remove-Item (Win "$Intercambio/*") -Recurse -Force -ErrorAction SilentlyContinue }
    $okMuestreador = $true
    if (-not $Desde -or $Desde -eq 'm8') { $okMuestreador = Probar-Muestreador $ModLocalOlmoe; Entregar @("$DirRes/prueba-muestreador.csv") }
    if (-not $okMuestreador) { "$AV el muestreador no paso la prueba: sigo, pero los datos de disco son dudosos" }

    Paso 'm8' {
        $disco = $null
        try {
            $l = $Raiz.Substring(0, 1)
            $d = Get-Partition -DriveLetter $l | Get-Disk | Get-PhysicalDisk
            $disco = [ordered]@{ unidad = "${l}:"; model = "$($d.Model)"; media_type = "$($d.MediaType)"; bus_type = "$($d.BusType)"; libre_gb = (Redondeo ((Get-PSDrive $l).Free / 1GB) 1) }
        } catch { $disco = [ordered]@{ error = $_.Exception.Message } }
        $mem = @(Get-CimInstance Win32_PhysicalMemory)
        $canales = $null
        try { $canales = (@($mem | ForEach-Object { "$($_.DeviceLocator)" }) -join ',') } catch {}
        $bat = @(Get-CimInstance Win32_Battery -ErrorAction SilentlyContinue)
        $esquema = (powercfg /getactivescheme | Out-String).Trim()
        $wifiAhorro = $null; try { $wifiAhorro = Leer-Ac '19cbb8fa-5279-450e-9fac-8a3d5fedd0c1' '12bbebe6-58d6-4636-95bb-3217ef867c1a' } catch {}
        $cab = Detectar-Cable
        $cableIp = if ($cab) { $cab.ip } else { $null }
        $inv = [ordered]@{
            equipo = $env:COMPUTERNAME; cpu = "$((Get-CimInstance Win32_Processor | Select-Object -First 1).Name)"; hilos_logicos = [Environment]::ProcessorCount
            ram_total_gb = (Redondeo ((Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory / 1GB) 2); ram_libre_gb = (Redondeo ((Get-CimInstance Win32_OperatingSystem).FreePhysicalMemory / 1MB) 2)
            pagefile = @(Get-CimInstance Win32_PageFileUsage -ErrorAction SilentlyContinue | ForEach-Object { [ordered]@{ ruta = "$($_.Name)"; asignado_mb = [int]$_.AllocatedBaseSize; pico_mb = [int]$_.PeakUsage } })
            modulos_ram = @($mem | ForEach-Object { [ordered]@{ ranura = "$($_.DeviceLocator)"; gb = [int]($_.Capacity / 1GB); mhz = [int]$_.Speed } })
            canales_nota = "modulos: $canales (los canales reales no los da WMI; se infieren de las ranuras)"
            disco_de_trabajo = $disco; plan_energia = $esquema; enchufada = $(if ($bat.Count -eq 0) { 'sin bateria (escritorio)' } else { "BatteryStatus=$($bat[0].BatteryStatus) (2 = con corriente alterna)" })
            suspension_ac_s_original = (Leer-Ac SUB_SLEEP STANDBYIDLE); wifi_ahorro_ac_original = $wifiAhorro; cable_ip = $cableIp; cable_apipa = [bool]($cab -and $cab.apipa)
            adaptadores = @(Get-NetAdapter -Physical | ForEach-Object { [ordered]@{ nombre = "$($_.Name)"; estado = "$($_.Status)"; velocidad = "$($_.LinkSpeed)"; tipo = "$($_.PhysicalMediaType)" } })
        }
        Guardar-Json "$DirRes/inventario-nodo.json" $inv
        Entregar @("$DirRes/inventario-nodo.json", "$Raiz/preparacion.json")
        Registrar 'M8' 'inventario del nodo' $true "disco $($disco.model) $($disco.media_type)/$($disco.bus_type); RAM $($inv.ram_total_gb) GB; cable: $(if ($cableIp) { "$cableIp$(if ($cab.apipa) { ' (APIPA, cable directo)' })" } else { 'sin cable' })"
    }

    Paso 'm1' {
        $modelo = if ($Seco) { $ModLocalOlmoe } else { $ModLocalQwen }
        $r = Invoke-Bench 'm1' @('-m', $modelo, '-p', "$PP1", '-n', "$TG1", '-r', "$Rep", '-t', "$Hilos") -Muestreo
        $f = @(Resumir-Json $r.json)
        $tg = $f | Where-Object { $_.tg -gt 0 } | Select-Object -First 1; $pp = $f | Where-Object { $_.pp -gt 0 } | Select-Object -First 1
        if ($r.codigo -ne 0 -or -not $tg) { throw "llama-bench salio con codigo $($r.codigo) y $($f.Count) filas" }
        $disk = @(Import-Csv $r.csv | Where-Object { Es-DiscoDe $_.disco $Raiz.Substring(0, 2) })
        $lecs = @($disk | ForEach-Object { Num $_.lecturas_s })
        Guardar-Json "$DirRes/m1.json" ([ordered]@{ modelo = (Split-Path $modelo -Leaf); hilos = $Hilos; repeticiones = $Rep; tg_rep1_tok_s = (Redondeo $tg.muestras[0] 3); tg_mediana_tok_s = (Redondeo $tg.mediana 3)
                tg_muestras = $tg.muestras; pp_rep1_tok_s = (Redondeo $pp.muestras[0] 3); pp_mediana_tok_s = (Redondeo $pp.mediana 3); disco_lecturas_s_max = ($lecs | Measure-Object -Maximum).Maximum
                disco_bytes_leidos_gb = (Redondeo ((@($disk | ForEach-Object { [double]$_.bytes_leidos_s }) | Measure-Object -Sum).Sum / 1e9) 3); carga = $r.carga; segundos = (Redondeo $r.segundos 0) })
        Entregar @("$DirRes/m1.json", $r.csv)
        Registrar 'M1' "local $(Split-Path $modelo -Leaf)" $true "tg rep1 $(Redondeo $tg.muestras[0] 2), mediana $(Redondeo $tg.mediana 2) tok/s; pp mediana $(Redondeo $pp.mediana 1)" '' "$($r.carga.carga_externa)"
    }

    Paso 'm7' {
        foreach ($d in 0, 512) {
            $r = Invoke-Bench "m7-d$d" @('-m', $ModLocalOlmoe, '-t', "$Hilos", '-p', $Lotes, '-n', '0', '-d', "$d", '-r', "$Rep", '-ngl', '0')
            $f = @(Resumir-Json $r.json)
            if ($r.codigo -ne 0 -or $f.Count -eq 0) { throw "t_lote d=$d : codigo $($r.codigo), filas $($f.Count)" }
            Guardar-Json "$DirRes/m7-d$d.json" ([ordered]@{ contexto = $d; hilos = $Hilos; repeticiones = $Rep; lotes = @($f | ForEach-Object { [ordered]@{ lote = $_.pp; avg_tok_s = (Redondeo $_.avg 3); sd = (Redondeo $_.sd 3); t_lote_ms = (Redondeo (1000.0 * $_.pp / $_.avg) 2); muestras = $_.muestras } }); carga = $r.carga })
            Entregar @("$DirRes/m7-d$d.json")
            Registrar "M7-d$d" "t_lote contexto $d" $true (($f | ForEach-Object { "$($_.pp):$(Redondeo (1000.0 * $_.pp / $_.avg) 0)ms" }) -join ' ') '' "$($r.carga.carga_externa)"
        }
    }

    Paso 'qwen' {
        if (-not $Seco -and (Test-Path (Win $ModLocalQwen))) { Remove-Item (Win $ModLocalQwen) -Force; "   copia de Qwen borrada: queda lugar para la cache de rpc-server" }
        else { "   nada que borrar (en -Seco no hay Qwen)" }
    }

    Paso 'red' {
        $reglas = @(
            @{ n = 'DEI-rpc-in'; d = 'DEI rpc-server'; p = 'TCP'; lp = "$Puerto" },
            @{ n = 'DEI-iperf-in'; d = 'DEI iperf3'; p = 'TCP'; lp = '5201' },
            @{ n = 'DEI-ping-in'; d = 'DEI ping'; p = 'ICMPv4'; lp = $null })
        # Con cable en el nodo, la principal publica su IP de cable en principal-cable.json (la escribe mientras espera el puerto RPC).
        $invRed = Get-Content "$DirRes/inventario-nodo.json" -Raw -ErrorAction SilentlyContinue | ConvertFrom-Json
        $pc = $null
        if ($invRed -and $invRed.cable_ip) {
            Write-Host "   cable en el nodo ($($invRed.cable_ip)): espero la IP de cable de la principal (hasta 5 min)..."
            $tc = Get-Date
            while (((Get-Date) - $tc).TotalMinutes -lt 5) {
                $pc = Get-Content (Win "$Intercambio/principal-cable.json") -Raw -ErrorAction SilentlyContinue | ConvertFrom-Json
                if ($pc) { break }
                Start-Sleep -Seconds 5
            }
        }
        # Cable al router (IP que no es 169.254, red Privada): las reglas normales (Privado) admiten tambien la IP de cable de la principal.
        $remotas = @($IpPrincipal)
        if ($invRed -and $invRed.cable_ip -and -not $invRed.cable_apipa -and $pc -and $pc.ip -and -not $pc.apipa) { $remotas += $pc.ip }
        $listaRem = $remotas -join ','
        foreach ($r in $reglas) {
            $a = @{ Name = $r.n; DisplayName = $r.d; Direction = 'Inbound'; Action = 'Allow'; Protocol = $r.p; Profile = 'Private'; RemoteAddress = $remotas }
            if ($r.lp) { $a.LocalPort = $r.lp } else { $a.IcmpType = 8 }
            $txt = "New-NetFirewallRule -Name $($r.n) -Direction Inbound -Action Allow -Protocol $($r.p) $(if ($r.lp) { "-LocalPort $($r.lp)" } else { '-IcmpType 8' }) -Profile Private -RemoteAddress $listaRem"
            Admin-Accion $txt { Get-NetFirewallRule -Name $r.n -ErrorAction SilentlyContinue | Remove-NetFirewallRule; New-NetFirewallRule @a | Out-Null }
        }
        # Cable directo (APIPA): solo ahi se crean las reglas -cable, para Publico y Privado, limitadas a la IP 169.254 de la principal.
        if ($invRed -and $invRed.cable_apipa) {
            if ($pc -and $pc.ip -and $pc.apipa) { Reglas-Cable $pc.ip }
            else { Write-Host "$AV la principal no informo una IP 169.254 de cable: sin reglas de cable (M9 va a fallar con el motivo)" }
        }
        Admin-Accion 'powercfg /change standby-timeout-ac 0' { powercfg /change standby-timeout-ac 0 }
        Registrar 'red' 'reglas DEI-* (Privado, solo la principal) y suspension AC a 0' $true "reglas $(@(Get-NetFirewallRule -Name 'DEI-*' -ErrorAction SilentlyContinue).Count); suspension AC $(Leer-Ac SUB_SLEEP STANDBYIDLE) s$(if ($SinAdmin) { ' (SinAdmin: nada se cambio)' } else { ' (original guardado)' })"
    }

    Paso 'servidor' {
        if (-not (Test-Path (Win "$BinLocal/ggml-rpc-server.exe"))) { throw 'falta ggml-rpc-server.exe' }
        $inv = Get-Content "$DirRes/inventario-nodo.json" -Raw -ErrorAction SilentlyContinue | ConvertFrom-Json
        $host_ = if ($inv -and $inv.cable_ip) { '0.0.0.0' } else { $IpNodo }   # con cable, escucha tambien por la IP del cable (M9)
        $srv = Start-Process (Win "$BinLocal/ggml-rpc-server.exe") -ArgumentList "-H $host_ -p $Puerto -t $Hilos -c" -PassThru -WindowStyle Hidden -RedirectStandardOutput (Win "$DirRes/rpc-server.out") -RedirectStandardError (Win "$DirRes/rpc-server.err")
        if (Iperf-Verificado) { $null = Start-Process (Win $Iperf) -ArgumentList '-s' -WindowStyle Hidden -RedirectStandardOutput (Win "$DirRes/iperf-server.out") -RedirectStandardError (Win "$DirRes/iperf-server.err") }
        else { "$AV iperf3 falta o su SHA256 no coincide ($Iperf): no se ejecuta; M5 no va a poder medirse" }
        Start-Sleep -Seconds 3
        if ($srv.HasExited) { throw "rpc-server salio al arrancar (codigo $($srv.ExitCode))" }
        Remove-Item "$DirRes/ram-servidor.csv" -ErrorAction SilentlyContinue
        $null = Start-Job -Name 'dei-ram' -ArgumentList "$DirRes/ram-servidor.csv" -ScriptBlock {
            param($csv)
            while ($true) {
                $os = Get-CimInstance Win32_OperatingSystem; $p = @(Get-Process ggml-rpc-server -ErrorAction SilentlyContinue)
                [pscustomobject]@{ t = (Get-Date).ToString('o'); ram_usada_mb = [int](($os.TotalVisibleMemorySize - $os.FreePhysicalMemory) / 1024); rpc_server_mb = [int](($p | Measure-Object WorkingSet64 -Sum).Sum / 1MB) } |
                    Export-Csv $csv -NoTypeInformation -Append -Encoding UTF8
                Start-Sleep -Seconds 1
            }
        }
        Registrar 'servidor' 'rpc-server con cache (-c) + iperf3 -s' $true "rpc-server PID $($srv.Id) en ${host_}:$Puerto"
    }

    Paso 'espera' {
        "   esperando $Intercambio/fin.flag (tope $TopeEsperaMin min)..."
        $t0 = Get-Date
        while (-not (Test-Path (Win "$Intercambio/fin.flag"))) {
            if (((Get-Date) - $t0).TotalMinutes -gt $TopeEsperaMin) { throw "paso el tope de $TopeEsperaMin min sin fin.flag" }
            if (@(Get-Process ggml-rpc-server -ErrorAction SilentlyContinue).Count -eq 0) { "$AV el rpc-server murio durante la espera" ; break }
            Start-Sleep -Seconds 5
        }
        Registrar 'espera' 'fin.flag de la principal' $true "tras $([int]((Get-Date) - $t0).TotalMinutes) min"
    }
}

# ======================= PRINCIPAL =======================
# Ping caliente (T0.8g): un job que manda un ping por vez, con pausa de 10 ms, y escribe una linea por paquete con el tramo vigente.
# Solo corre en dos lugares: M3p (atado al benchmark: se corta con un archivo de parada) y el tramo final, solo, sin benchmark.
# Nunca en paralelo con M2, M3, M4 ni M9: en T0.8f el ping con pausa de 10 ms bajo tg ~16 % dentro del script (CLAUDE.md).
# Windows redondea la pausa a ~15,6 ms: ~64 pings/s en la practica.
function Iniciar-Ping([string]$csv, [int]$segMax) {
    if (Get-Job -Name 'dei-ping' -ErrorAction SilentlyContinue) { throw 'ya hay un ping caliente en marcha' }
    Remove-Item $csv, (Win "$DirRes/ping-parar.flag") -ErrorAction SilentlyContinue
    $pausaMs = 10
    $null = Start-Job -Name 'dei-ping' -ArgumentList $IpNodo, $segMax, $csv, (Win "$DirRes/tramo.txt"), $pausaMs, (Win "$DirRes/ping-parar.flag") -ScriptBlock {
        param($ip, $seg, $csv, $tramoArchivo, $pausa, $parar)
        $w = New-Object IO.StreamWriter($csv, $false, (New-Object Text.UTF8Encoding $false)); $w.AutoFlush = $true   # una linea por paquete, al momento
        $w.WriteLine('t,seq,estado,rtt_ms,tramo')
        $p = New-Object System.Net.NetworkInformation.Ping; $fin = (Get-Date).AddSeconds($seg); $i = 0; $tramo = 'inicio'
        while ((Get-Date) -lt $fin -and -not [IO.File]::Exists($parar)) {
            if ($i % 50 -eq 0) { try { $tramo = [IO.File]::ReadAllText($tramoArchivo).Trim() } catch {} }
            $t = (Get-Date).ToString('o')
            try { $r = $p.Send($ip, 1000); $w.WriteLine("$t,$i,$($r.Status),$($r.RoundtripTime),$tramo") } catch { $w.WriteLine("$t,$i,Error,,$tramo") }
            $i++
            if ($pausa -gt 0) { Start-Sleep -Milliseconds $pausa }
        }
        $w.Close()
    }
}
function Detener-Ping {
    [IO.File]::WriteAllText((Win "$DirRes/ping-parar.flag"), 'parar')
    Get-Job -Name 'dei-ping' -ErrorAction SilentlyContinue | ForEach-Object { Wait-Job $_ -Timeout 15 | Out-Null; Stop-Job $_ -ErrorAction SilentlyContinue; Remove-Job $_ -Force -ErrorAction SilentlyContinue }
}
# RTT p50/p95/max de cada tramo del CSV de ping (el RTT de .NET es entero en ms).
function Resumir-Ping([string]$csv, [string]$id, [string]$nombre) {
    $f = @(Import-Csv $csv)
    if ($f.Count -eq 0) { throw "el CSV de ping $csv esta vacio" }
    $tramos = @(); $txt = @()
    foreach ($g in ($f | Group-Object tramo)) {
        $ok = @($g.Group | Where-Object { $_.estado -eq 'Success' } | ForEach-Object { Num $_.rtt_ms })
        if ($ok.Count -eq 0) { $tramos += [ordered]@{ tramo = $g.Name; enviados = $g.Count; respuestas = 0; perdidos = $g.Count; p50_ms = $null; p95_ms = $null; max_ms = $null }; $txt += "$($g.Name): sin respuestas ($($g.Count) enviados)"; continue }
        $o = @($ok | Sort-Object)
        $q = [ordered]@{ tramo = $g.Name; enviados = $g.Count; respuestas = $ok.Count; perdidos = $g.Count - $ok.Count; p50_ms = (Mediana $ok); p95_ms = $o[[int][Math]::Floor(0.95 * ($o.Count - 1))]; max_ms = $o[-1] }
        $tramos += $q; $txt += "$($q.tramo): p50 $($q.p50_ms) / p95 $($q.p95_ms) / max $($q.max_ms) ms ($($q.respuestas)/$($q.enviados))"
    }
    Guardar-Json "$DirRes/$id.json" ([ordered]@{ destino = $IpNodo; pausa_ms = 10; paquetes = $f.Count; tramos = @($tramos) })
    Registrar $id $nombre $true ($txt -join ' | ')
}
function Set-Tramo([string]$nombre) {
    [IO.File]::WriteAllText((Win "$DirRes/tramo.txt"), $nombre)
    [pscustomobject]@{ t = (Get-Date).ToString('o'); tramo = $nombre } | Export-Csv "$DirRes/marcas-tramos.csv" -NoTypeInformation -Append -Encoding UTF8
}

function Bench-Rpc([string]$id, [string]$nombre, [string]$modelo, [int]$ngl, [string]$ip) {
    Set-Tramo $id
    $r = Invoke-Bench $id @('-v', '-m', $modelo, '-t', "$Hilos", '-p', "$PP", '-n', "$TG", '-r', "$Rep", '--rpc', "${ip}:$Puerto", '-ngl', "$ngl") -Muestreo
    Set-Tramo "$id-fin"
    $f = @(Resumir-Json $r.json); $rep = Leer-Reparto $r.err
    $tg = $f | Where-Object { $_.tg -gt 0 } | Select-Object -First 1; $pp = $f | Where-Object { $_.pp -gt 0 } | Select-Object -First 1
    if ($r.codigo -ne 0 -or -not $tg) { throw "llama-bench salio con codigo $($r.codigo) y $($f.Count) filas" }
    Guardar-Json "$DirRes/$id.json" ([ordered]@{ modelo = (Split-Path $modelo -Leaf); ngl = $ngl; ip = $ip; hilos = $Hilos; repeticiones = $Rep; tg_mediana_tok_s = (Redondeo $tg.mediana 3); tg_muestras = $tg.muestras; pp_mediana_tok_s = (Redondeo $pp.mediana 3)
            pp_muestras = $pp.muestras; reparto = $rep.texto; reparto_verificado = $rep.verificable; carga = $r.carga; segundos = (Redondeo $r.segundos 0) })
    $verif = if ($rep.verificable) { $rep.texto } else { 'reparto NO verificable en el log' }
    Registrar $id $nombre $true "tg $(Redondeo $tg.mediana 2) tok/s, pp $(Redondeo $pp.mediana 1) tok/s; $verif" '' "$($r.carga.carga_externa)"
}

function Rol-Principal {
    Remove-Item "$Intercambio/fin.flag", "$Intercambio/nodo-listo.flag" -ErrorAction SilentlyContinue
    if (-not (Test-Path "$BinLocal/llama-bench.exe")) { throw "falta $BinLocal/llama-bench.exe" }
    if (-not $Desde) { $null = Probar-Muestreador $ModLocalOlmoe }

    Paso 'lote512' {
        $r = Invoke-Bench 'lote512' @('-m', $ModLocalOlmoe, '-t', "$Hilos", '-p', $Lotes, '-n', '0', '-d', '512', '-r', "$Rep", '-ngl', '0')
        $f = @(Resumir-Json $r.json)
        if ($r.codigo -ne 0 -or $f.Count -eq 0) { throw "t_lote d=512: codigo $($r.codigo), filas $($f.Count)" }
        Guardar-Json "$DirRes/lote512.json" ([ordered]@{ contexto = 512; hilos = $Hilos; repeticiones = $Rep; lotes = @($f | ForEach-Object { [ordered]@{ lote = $_.pp; avg_tok_s = (Redondeo $_.avg 3); sd = (Redondeo $_.sd 3); t_lote_ms = (Redondeo (1000.0 * $_.pp / $_.avg) 2); muestras = $_.muestras } }); carga = $r.carga })
        Registrar 'M7-p512' 't_lote contexto 512 (principal)' $true (($f | ForEach-Object { "$($_.pp):$(Redondeo (1000.0 * $_.pp / $_.avg) 0)ms" }) -join ' ') '' "$($r.carga.carga_externa)"
    }

    Paso 'esperarpc' {
        "   esperando ${IpNodo}:$Puerto (tope 90 min)..."
        $t0 = Get-Date
        $cabP = Detectar-Cable   # el nodo lo lee para abrir reglas de cable directo (APIPA); se reescribe en cada vuelta porque el nodo limpia la carpeta al arrancar
        while (-not (Test-NetConnection -ComputerName $IpNodo -Port $Puerto -InformationLevel Quiet -WarningAction SilentlyContinue)) {
            if (((Get-Date) - $t0).TotalMinutes -gt 90) { throw 'el puerto RPC no respondio en 90 min' }
            try { New-Item -ItemType Directory -Force (Win $Intercambio) | Out-Null; Guardar-Json "$Intercambio/principal-cable.json" ([ordered]@{ ip = $(if ($cabP) { $cabP.ip } else { $null }); apipa = [bool]($cabP -and $cabP.apipa) }) } catch {}
            Start-Sleep -Seconds 10
        }
        Registrar 'esperarpc' 'puerto RPC del nodo' $true "respondio tras $([int]((Get-Date) - $t0).TotalMinutes) min"
    }

    try {
        Paso 'ping200' {
            Set-Tramo 'ping200'
            $p = New-Object System.Net.NetworkInformation.Ping; $filas = @()
            for ($i = 0; $i -lt 200; $i++) {
                $t = (Get-Date).ToString('o')
                try { $r = $p.Send($IpNodo, 1000); $filas += [pscustomobject]@{ t = $t; seq = $i; estado = "$($r.Status)"; rtt_ms = $r.RoundtripTime } } catch { $filas += [pscustomobject]@{ t = $t; seq = $i; estado = 'Error'; rtt_ms = $null } }
            }
            $filas | Export-Csv "$DirRes/ping-200.csv" -NoTypeInformation -Encoding UTF8
            $ok = @($filas | Where-Object { $_.estado -eq 'Success' } | ForEach-Object { [double]$_.rtt_ms })
            if ($ok.Count -eq 0) { throw 'ningun ping respondio (regla DEI-ping-in?)' }
            $ord = @($ok | Sort-Object)
            Guardar-Json "$DirRes/ping-200.json" ([ordered]@{ destino = $IpNodo; enviados = 200; respuestas = $ok.Count; perdidos = 200 - $ok.Count; mediana_ms = (Mediana $ok); p95_ms = $ord[[int][Math]::Floor(0.95 * ($ok.Count - 1))]; max_ms = $ord[-1]; sobre_50ms = @($ok | Where-Object { $_ -gt 50 }).Count })
            Registrar 'M6a' '200 pings seguidos sin trafico' $true "mediana $(Mediana $ok) ms, p95 $($ord[[int][Math]::Floor(0.95 * ($ok.Count - 1))]) ms, max $($ord[-1]) ms, perdidos $(200 - $ok.Count)"
        }
        # Calentamiento descartado (T0.8f, ajuste a): la primera corrida por RPC paga la subida de pesos y el grafo en frio.
        # Va despues de levantar rpc-server y de los 200 pings sin trafico, y antes del ping caliente y de M3: corre SIN ping. No entra a ningun resultado.
        Paso 'calentamiento' {
            Write-Host "   calentamiento DESCARTADO: OLMoE -ngl 9 por RPC, -p 16 -n 8 -r 1, antes de M3 (no se usa en ninguna medicion)"
            $r = Invoke-Bench 'calentamiento' @('-v', '-m', $ModLocalOlmoe, '-t', "$Hilos", '-p', '16', '-n', '8', '-r', '1', '--rpc', "${IpNodo}:$Puerto", '-ngl', '9')
            $f = @(Resumir-Json $r.json); $tg = $f | Where-Object { $_.tg -gt 0 } | Select-Object -First 1
            if ($r.codigo -ne 0 -or -not $tg) { throw "el calentamiento salio con codigo $($r.codigo)" }
            Registrar 'calentamiento' 'calentamiento descartado antes de M3' $true "tg $(Redondeo $tg.mediana 2) tok/s (descartado)" '' "$($r.carga.carga_externa)"
        }
        # T0.8g: M3, M4, M2 y M9 corren SIN ping en paralelo; el costo del ping se mide aparte en M3p.
        Paso 'm3' { Bench-Rpc 'm3' 'OLMoE config B (-ngl 9) por RPC' $ModLocalOlmoe 9 $IpNodo }
        # M3p: el mismo comando que M3, con ping caliente en paralelo. El ping arranca 5 s antes del paso y se corta 5 s despues de que termina (atado al benchmark).
        Paso 'm3p' {
            Write-Host '   M3p: M3 con ping caliente (pausa 10 ms); el ping arranca 5 s antes y se corta 5 s despues'
            Set-Tramo 'm3p-ping-previo'
            Iniciar-Ping "$DirRes/ping-m3p.csv" 900
            Start-Sleep -Seconds 5
            try { Bench-Rpc 'm3p' 'M3p: OLMoE config B (-ngl 9) por RPC, CON ping caliente' $ModLocalOlmoe 9 $IpNodo }
            finally { Set-Tramo 'm3p-ping-posterior'; Start-Sleep -Seconds 5; Detener-Ping }
            Resumir-Ping "$DirRes/ping-m3p.csv" 'M6b' 'RTT por tramo del ping durante M3p'
            $a = Get-Content "$DirRes/m3.json" -Raw -ErrorAction SilentlyContinue | ConvertFrom-Json; $b = Get-Content "$DirRes/m3p.json" -Raw | ConvertFrom-Json
            if (-not $a) { Registrar 'costo-ping' 'costo del ping (tg M3p / tg M3 - 1)' $false '' 'falta m3.json: M3 fallo, no hay base para comparar'; return }
            $c = Redondeo (($b.tg_mediana_tok_s / $a.tg_mediana_tok_s - 1) * 100) 1
            Guardar-Json "$DirRes/costo-ping.json" ([ordered]@{ tg_m3_tok_s = $a.tg_mediana_tok_s; tg_m3p_tok_s = $b.tg_mediana_tok_s; costo_pct = $c; cpu_previa_m3 = $a.carga.cpu_total_pct; cpu_previa_m3p = $b.carga.cpu_total_pct })
            Registrar 'costo-ping' 'costo del ping = tg M3p / tg M3 - 1' $true "$c % (M3 $($a.tg_mediana_tok_s) tok/s -> M3p $($b.tg_mediana_tok_s) tok/s)"
        }
        Paso 'm4' {
            Bench-Rpc 'm4' 'OLMoE config E (-ngl 13) por RPC' $ModLocalOlmoe 13 $IpNodo
            $rep = Leer-Reparto "$DirRes/m4.err"
            $okE = ($rep.locales.Count -eq 4 -and $rep.locales[0] -eq 0 -and $rep.locales[-1] -eq 3)
            Registrar 'M4v' 'capas 0-3 quedan en la principal (config E)' $okE $rep.texto
        }
        Paso 'm2' {
            if ($Seco) { Bench-Rpc 'm2' 'M2 (en -Seco: OLMoE -ngl 9 por RPC)' $ModLocalOlmoe 9 $IpNodo }
            else {
                Bench-Rpc 'm2' 'Qwen3-30B-A3B por RPC, 24 capas por maquina (-ngl 25)' $ModLocalQwen 25 $IpNodo
                $rep = Leer-Reparto "$DirRes/m2.err"
                $okR = ($rep.locales.Count -eq 24 -and $rep.locales[0] -eq 0 -and $rep.locales[-1] -eq 23)
                Registrar 'M2v' '24 capas en cada maquina (log -v)' $okR $rep.texto
            }
        }
        Paso 'm5' {
            if (-not (Iperf-Verificado)) { throw "iperf3 falta o su SHA256 no coincide ($Iperf)" }
            Set-Tramo 'm5'
            $res = @()
            foreach ($sentido in 'normal', 'inverso') {
                for ($i = 1; $i -le 3; $i++) {
                    $a = @('-c', $IpNodo, '-t', "$SegIperf", '-J'); if ($sentido -eq 'inverso') { $a += '-R' }
                    $salida = & (Win $Iperf) @a 2>&1 | Out-String
                    $j = $salida | ConvertFrom-Json
                    $mbps = [double]$j.end.sum_received.bits_per_second / 1e6
                    $res += [pscustomobject]@{ sentido = $sentido; rep = $i; mbps = (Redondeo $mbps 1); reintentos = $j.end.sum_sent.retransmits }
                    "   iperf3 $sentido #$i : $(Redondeo $mbps 1) Mbps"
                }
            }
            Set-Tramo 'm5-fin'
            $res | Export-Csv "$DirRes/m5-iperf.csv" -NoTypeInformation -Encoding UTF8
            $mN = Mediana @($res | Where-Object { $_.sentido -eq 'normal' } | ForEach-Object { [double]$_.mbps }); $mI = Mediana @($res | Where-Object { $_.sentido -eq 'inverso' } | ForEach-Object { [double]$_.mbps })
            Guardar-Json "$DirRes/m5.json" ([ordered]@{ segundos = $SegIperf; principal_a_nodo_mbps = @($res | Where-Object { $_.sentido -eq 'normal' } | ForEach-Object { $_.mbps }); nodo_a_principal_mbps = @($res | Where-Object { $_.sentido -eq 'inverso' } | ForEach-Object { $_.mbps }); mediana_normal = $mN; mediana_inverso = $mI })
            Registrar 'M5' 'iperf3 TCP en los dos sentidos (3 x cada uno)' $true "principal->nodo mediana $mN Mbps; nodo->principal $mI Mbps"
        }
        Paso 'm9' {
            $invOk = (Verificar-Archivo 'inventario-nodo.json')
            if (-not $invOk) { Registrar 'M9' 'enlace cableado del nodo' $false '' 'no pude verificar inventario-nodo.json contra el manifiesto'; return }
            $inv = Get-Content "$Intercambio/inventario-nodo.json" -Raw | ConvertFrom-Json
            if (-not $inv.cable_ip) { Registrar 'M9' 'enlace cableado del nodo' $true 'sin cable' ''; return }
            $ipC = $inv.cable_ip
            $cabP = Detectar-Cable
            if ($inv.cable_apipa) {
                # Cable directo sin DHCP: solo es alcanzable si la principal tambien tiene un cable con IP 169.254.
                if (-not ($cabP -and $cabP.apipa)) { Registrar 'M9' "cable directo del nodo $ipC (APIPA)" $false '' 'la principal no tiene un adaptador cableado con IP 169.254 y enlace activo'; return }
                $rutaM9 = "cable directo: principal $($cabP.ip) -> nodo $ipC"
            } elseif ($cabP -and -not $cabP.apipa) {
                # Cable al router (IP que no es 169.254, red Privada): se usan las IPs de cable de las dos maquinas con las reglas normales.
                $rutaM9 = "cable al router: principal $($cabP.ip) -> nodo $ipC"
            } else {
                $rutaM9 = "principal por Wi-Fi -> nodo por cable $ipC (la principal no tiene cable con IP de router)"
            }
            Set-Tramo 'm9'
            # ping + iperf3 + M2 por la IP del cable (reutiliza los mismos bloques con otra IP)
            $p = New-Object System.Net.NetworkInformation.Ping; $ok = @()
            for ($i = 0; $i -lt 200; $i++) { try { $r = $p.Send($ipC, 1000); if ($r.Status -eq 'Success') { $ok += [double]$r.RoundtripTime } } catch {} }
            $m5 = @()
            foreach ($sentido in 'normal', 'inverso') { $a = @('-c', $ipC, '-t', "$SegIperf", '-J'); if ($sentido -eq 'inverso') { $a += '-R' }; $m5 += [double](((& (Win $Iperf) @a 2>&1 | Out-String) | ConvertFrom-Json).end.sum_received.bits_per_second / 1e6) }
            $modelo = if ($Seco) { $ModLocalOlmoe } else { $ModLocalQwen }; $ngl = if ($Seco) { 9 } else { 25 }
            Bench-Rpc 'm9-m2' "M9: M2 por la IP del cable $ipC" $modelo $ngl $ipC
            Registrar 'M9' "por cable $ipC" $true "ping mediana $(Mediana $ok) ms; iperf3 $(Redondeo $m5[0] 0)/$(Redondeo $m5[1] 0) Mbps" "ruta: $rutaM9"
        }
        if ($Seco -and -not $SinExtra) {
            Paso 'extra' {
                $r = Invoke-Bench 'extra-qwen-hdd' @('-m', $ModLocalQwen, '-p', '0', '-n', '16', '-r', '1', '-t', "$Hilos", '-v') -Muestreo -Marcador 'sched_reserve: reserving'
                $f = @(Resumir-Json $r.json); $tg = $f | Where-Object { $_.tg -gt 0 } | Select-Object -First 1
                $s = Resumir-Extra $r.csv
                if (-not $s) { throw "sin muestras de D: en la fase de generacion (codigo $($r.codigo))" }
                $s['tg_tok_s'] = $(if ($tg) { Redondeo $tg.avg 3 } else { $null }); $s['carga'] = $r.carga
                Guardar-Json "$DirRes/extra-qwen-hdd.json" $s
                Registrar 'EXTRA' 'Qwen desde D: (HDD), solo generacion' $true "$($s.lecturas_s_mediana) lect/s (max $($s.lecturas_s_max)), $($s.kb_por_lectura_mediana) KB/lectura, $($s.muestras_generacion) muestras"
            }
        }
        # M6: el ping caliente largo corre SOLO, sin ningun benchmark, al final y antes de fin.flag.
        Paso 'pinglargo' {
            Write-Host "   ping caliente largo, solo (sin benchmark): $SegPing s"
            Set-Tramo 'ping-largo'
            Iniciar-Ping "$DirRes/ping-largo.csv" $SegPing
            Get-Job -Name 'dei-ping' | Wait-Job -Timeout ($SegPing + 60) | Out-Null
            Detener-Ping
            Resumir-Ping "$DirRes/ping-largo.csv" 'M6c' "ping caliente largo ($SegPing s, sin trafico)"
        }
    } finally {
        Get-Job -Name 'dei-ping' -ErrorAction SilentlyContinue | ForEach-Object { Wait-Job $_ -Timeout 5 | Out-Null; Stop-Job $_ -ErrorAction SilentlyContinue; Remove-Job $_ -Force -ErrorAction SilentlyContinue }
    }
    Paso 'fin' {
        [IO.File]::WriteAllText((Win "$Intercambio/fin.flag"), (Get-Date).ToString('o'))
        "   fin.flag escrito; espero 'entregado' del nodo (hasta $(if ($Seco) { 3 } else { 15 }) min)"
        $t0 = Get-Date
        while (-not (Test-Path (Win "$Intercambio/manifiesto-nodo.txt")) -or -not (Test-Path (Win "$Intercambio/nodo-listo.flag"))) {
            if (((Get-Date) - $t0).TotalMinutes -gt $(if ($Seco) { 3 } else { 15 })) { break }
            Start-Sleep -Seconds 3
        }
        $man = @(Get-Content (Win "$Intercambio/manifiesto-nodo.txt") -ErrorAction SilentlyContinue | Where-Object { $_ -match '^[0-9A-F]{64}\s+' } | ForEach-Object { ($_ -split '\s+', 2)[1] })
        $buenos = @(); $malos = @()
        foreach ($n in $man) { if (Verificar-Archivo $n) { $buenos += $n } else { $malos += $n } }
        Registrar 'hashes' 'SHA256 de lo que entrego el nodo' ($malos.Count -eq 0 -and $buenos.Count -gt 0) "$($buenos.Count) verificados, $($malos.Count) con error" ($malos -join ',')
        New-Item -ItemType Directory -Force "$DirRes/nodo" | Out-Null
        foreach ($n in $buenos) { Copy-Item (Win "$Intercambio/$n") (Win "$DirRes/nodo/$n") -Force }
        # JSON consolidado con campos elegidos (los .json de cada medicion ya son asi); lo del nodo solo si su hash coincidio.
        $leer = { param($f) if (Test-Path $f) { Get-Content $f -Raw | ConvertFrom-Json } else { $null } }
        $med = [ordered]@{}
        foreach ($id in 'lote512', 'm3', 'm3p', 'costo-ping', 'm4', 'm2', 'm5', 'ping-200', 'M6b', 'M6c', 'extra-qwen-hdd') { $med[$id] = (& $leer "$DirRes/$id.json") }
        $nod = [ordered]@{}
        foreach ($id in 'inventario-nodo', 'm1', 'm7-d0', 'm7-d512') { $nod[$id] = $(if ($buenos -contains "$id.json") { & $leer "$DirRes/nodo/$id.json" } else { $null }) }
        $res = @(Import-Csv $CsvResumen | Group-Object id | ForEach-Object { $_.Group | Select-Object -Last 1 } | ForEach-Object { [ordered]@{ id = $_.id; ok = ($_.ok -eq 'True'); valor = $_.valor } })
        $repoBench = Join-Path $PSScriptRoot '../docs/benchmarks'
        if (Test-Path $repoBench) {
            $nombreJson = "$(if ($Seco) { 'seco' } else { 'sesion' })-$env:COMPUTERNAME.json"
            Guardar-Json (Join-Path (Resolve-Path $repoBench).Path $nombreJson) ([ordered]@{ equipo = $env:COMPUTERNAME; fecha = (Get-Date).ToString('o'); modo = $sub; hilos = $Hilos; principal = $med; nodo = $nod; resumen = $res })
            "   consolidado en docs/benchmarks/$nombreJson"
        }
    }
}

# ---------- resumen de una pantalla ----------
function Resumen-Final {
    Write-Host "`n================ RESUMEN ($Rol, $(if ($Seco) { 'SECO' } else { 'REAL' })) ================"
    $filas = @()
    foreach ($c in @($CsvResumen) + $(if ($Rol -eq 'Principal') { "$DirRes/nodo/resumen-nodo.csv" } else { @() })) { if (Test-Path $c) { $filas += @(Import-Csv $c) } }
    $ultimo = $filas | Group-Object id | ForEach-Object { $_.Group | Select-Object -Last 1 }
    foreach ($f in $ultimo) { Write-Host ("{0} {1,-12} {2,-52} {3} {4}" -f $(if ($f.ok -eq 'True') { $OK } else { $NO }), $f.id, $f.nombre, $f.valor, $f.detalle) }
    Write-Host "Duracion de esta corrida: $([int]((Get-Date) - $script:inicio).TotalMinutes) min"
}

# ======================= ejecucion =======================
try {
    if ($Rol -eq 'Nodo') { Rol-Nodo } else { Rol-Principal }
} finally {
    if ($Rol -eq 'Nodo') {
        Paso 'limpieza' {
            Entregar @("$DirRes/resumen-nodo.csv", "$DirRes/ram-servidor.csv", "$DirRes/rpc-server.err", "$DirRes/rpc-server.out", "$DirRes/iperf-server.out")
            Get-Job -Name 'dei-ram' -ErrorAction SilentlyContinue | ForEach-Object { Stop-Job $_; Remove-Job $_ -Force }   # suelta el CSV antes de copiarlo
            Get-Process ggml-rpc-server, iperf3 -ErrorAction SilentlyContinue | Stop-Process -Force
            Start-Sleep -Seconds 2
            $script:entregaOk = $true
            Entregar @(Get-ChildItem (Win $DirRes) -File | Where-Object { $_.Name -ne 'comandos-sinadmin.log' } | ForEach-Object { Ruta $_.FullName })   # todo, no solo lo ultimo: reintenta lo que fallo antes
            # Solo con todo entregado se marca 'entregado' (de eso depende que la limpieza pueda borrar la copia local).
            if ($script:entregaOk -and (Test-Path (Win "$Intercambio/manifiesto-nodo.txt"))) { [IO.File]::WriteAllText((Win "$DirRes/entregado.flag"), 'ok'); [IO.File]::WriteAllText((Win "$Intercambio/nodo-listo.flag"), (Get-Date).ToString('o')) }
            Resumen-Final   # antes de limpiar: la limpieza borra la carpeta con el CSV del resumen
            $script:resumenListo = $true
            Limpiar-Todo $true   # recien ahora se suelta la conexion a la compartida
        }
    }   # la principal no corre Limpiar-Todo: en -Seco cortaria la conexion y el servidor del nodo
    if (-not $script:resumenListo) { Resumen-Final }
}
