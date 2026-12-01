# Mide una "puerta" (repartido contra una maquina sola) con texto real, en UNA sesion y con orden rotado.
# Corre en la PC; para tandas largas lanzar con Start-Process (no como tarea de la sesion). Solo ASCII. Nada en paralelo.
#
# Uso (ejemplo, Qwen3 Q6_K, 5 vueltas, con y sin flash attention):
#   powershell -File scripts\medir-puerta.ps1 -PlanBase plan.toml -ModeloSola C:\Users\dei\dei-nodo\Qwen3-30B-A3B-Q6_K.gguf `
#     -HerramientaSola dei -Tokens 256 -Vueltas 5 -Configs 'R,R-FA,S' -Ip 192.168.1.166 -Llave C:\Users\yo\.ssh\llave `
#     -DeiLocal D:\...\dei.exe -DeiRemoto C:\Users\dei\dei-nodo\dei-t139.exe -ArgsNodo '--hilos 6 --mmap' -Salida D:\crudos
#
# Parametros:
#  -PlanBase         plantilla TOML del plan; el marcador {DIR} se reemplaza por la multiaddr del nodo (ver docs de `dei red generar`).
#  -ModeloSola       ruta (en la maquina remota) del modelo entero para la configuracion "sola".
#  -HerramientaSola  dei (dei generar --sin-repack) o srv (llama-server --no-repack, /completion; tok/s con 3 decimales).
#  -Tokens, -Vueltas tokens de la medida y numero de vueltas. Antes de cada medida hay un calentamiento de 32 tokens (descartado).
#  -Configs          lista separada por comas. Empieza con R = repartido (R-FA: ademas --flash-attn off en coordinador y nodo);
#                    cualquier otro nombre = maquina sola. El orden rota: la vuelta v empieza en la posicion (v-1) mod n.
#  -Ip, -Llave       maquina remota (ssh con llave, sin contrasena).
#  -DeiLocal, -DeiRemoto  dei.exe de esta PC y su copia en la remota (misma version).
#  -ArgsNodo         flags extra del nodo (p. ej. '--hilos 6 --mmap --sin-repack --bloques C:\...').
#  -ArgsCoord        flags extra del coordinador (p. ej. '--sin-repack'); se agrega --mmap solo si el reintento por RAM lo pide.
#  -Salida           carpeta de crudos: <cfg>-v<n>-{calentamiento,medida}.txt(.err) para R; <cfg>-v<n>\ para las solas; sesion.log.
#  -Tope             hora limite (cadena de fecha); no se arrancan corridas nuevas despues. -UmbralCpu: CPU maxima de fondo remota.
# Reintentos: si el primer intento de R falla (sin JSON en la salida) se guarda su stderr completo como *.intento<k>.err
# (con las lineas "conexion directa ... cerrada") y se cuenta en sesion.log como PRIMER_INTENTO_FALLO.
param(
    [Parameter(Mandatory)][string]$PlanBase, [Parameter(Mandatory)][string]$ModeloSola,
    [ValidateSet('dei', 'srv')][string]$HerramientaSola = 'dei', [int]$Tokens = 128, [int]$Vueltas = 3, [string]$Configs = 'R,S',
    [Parameter(Mandatory)][string]$Ip, [Parameter(Mandatory)][string]$Llave,
    [Parameter(Mandatory)][string]$DeiLocal, [Parameter(Mandatory)][string]$DeiRemoto,
    [string]$ArgsNodo = '--hilos 6 --mmap', [string]$ArgsCoord = '', [string]$ClaveCoord = 'D:\dev\tmp\puerta-coord.key',
    [string]$Salida = 'D:\dev\tmp\puerta', [int]$LimiteMin = 25, [string]$Tope = '', [double]$UmbralCpu = 25,
    [string]$Srv = 'C:\Users\dei\dei-nodo\srv\llama-server.exe'
)
$ErrorActionPreference = 'Continue'
$env:TEMP = 'D:\dev\tmp'
$SshA = @('-q', '-i', $Llave, '-o', 'BatchMode=yes', '-o', 'ServerAliveInterval=30')
$Utf8 = New-Object Text.UTF8Encoding($false)
$Vacio = 'D:\dev\tmp\vacio.txt'; [IO.File]::WriteAllText($Vacio, '')
$D = $Salida; New-Item -ItemType Directory -Force $D | Out-Null
$Dir = Split-Path $DeiRemoto
$Prompt = 'Write a very long story about a dragon and a train journey. The dragon is old and tired, the train crosses the mountains at night, and the passengers slowly discover who the dragon really is. Keep writing at least 600 words.'
$Lista = $Configs.Split(',')
function Log($t) { Add-Content (Join-Path $D 'sesion.log') ("{0} {1}" -f (Get-Date -Format 's'), $t) }
function Remoto([string]$cmd) { & ssh.exe -n @SshA "dei@$Ip" $cmd }
function Remoto-Ps([string]$ps) { $c = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($ps)); & ssh.exe -n @SshA "dei@$Ip" "powershell -NoProfile -EncodedCommand $c" 2>$null }
function Mata-Remota { Remoto-Ps 'Get-Process dei*,llama* -EA 0 | Stop-Process -Force; Start-Sleep 2; (Get-Process dei*,llama* -EA 0 | Measure-Object).Count' }
function Ram-Pc { Add-Type -AssemblyName Microsoft.VisualBasic; '{0:F2}' -f ((New-Object Microsoft.VisualBasic.Devices.ComputerInfo).AvailablePhysicalMemory / 1GB) }
function Estado-Remota {
    $ps = '$c=(Get-Counter ''\Procesador(_Total)\% de tiempo de procesador'' -SampleInterval 1 -MaxSamples 3).CounterSamples | Measure-Object CookedValue -Average; Add-Type -AssemblyName Microsoft.VisualBasic; $ci=New-Object Microsoft.VisualBasic.Devices.ComputerInfo; "{0:F1} {1:F2} {2}" -f $c.Average, ($ci.AvailablePhysicalMemory/1GB), (Get-Process dei*,llama* -EA 0 | Measure-Object).Count'
    return ((Remoto-Ps $ps) -join ' ')
}
function Espera-Escucha($errf) {
    foreach ($i in 1..300) {
        if (Test-Path $errf) { $l = Get-Content $errf | Where-Object { $_ -like 'escuchando en *' } | Select-Object -First 1; if ($l) { return $l.Substring(14).Trim() } }
        Start-Sleep 1
    }
    throw "el nodo no dijo donde escucha ($errf)"
}
function Inicia-Nodo([string]$nom, [string]$extra) {
    $nerr = Join-Path $D "nodo-$nom.err"; Remove-Item $nerr -EA 0
    $script:ns = Start-Process ssh.exe -ArgumentList ($SshA + @("dei@$Ip", "cmd /c $DeiRemoto nodo --escuchar /ip4/0.0.0.0/tcp/47001 --clave $Dir\nodo.key $ArgsNodo $extra")) -RedirectStandardInput $Vacio -RedirectStandardOutput (Join-Path $D "nodo-$nom.out") -RedirectStandardError $nerr -PassThru -WindowStyle Hidden
    return (Espera-Escucha $nerr)
}
function Para-Nodo { Stop-Process -Id $script:ns.Id -Force -EA 0; Start-Sleep 2; Log "en la remota tras matar el nodo: $(Mata-Remota)" }
function Espera-Reposo([string]$nom) {
    foreach ($i in 1..8) {
        $e = Estado-Remota; Log "antes de $nom (cpu% ram_libre_gb procesos): $e | RAM libre PC GB: $(Ram-Pc)"
        $cpu = 0; [double]::TryParse(($e -split ' ')[0].Replace(',', '.'), [Globalization.NumberStyles]::Float, [Globalization.CultureInfo]::InvariantCulture, [ref]$cpu) | Out-Null
        if ($cpu -le $UmbralCpu) { return }
        Log "CPU de fondo $cpu > $UmbralCpu; espero 30 s"; Start-Sleep 30
    }
}

function Corrida-R([string]$cfg, [string]$nom) {
    $fa = if ($cfg -like '*-FA') { @('--flash-attn', 'off') } else { @() }
    $dir = Inicia-Nodo $nom ($fa -join ' ')
    $plan = Join-Path $D "plan-$nom.toml"
    [IO.File]::WriteAllText($plan, ((Get-Content $PlanBase -Raw) -replace '\{DIR\}', $dir), $Utf8)
    $mmapPc = @()
    try {
        foreach ($par in @(@('calentamiento', 32), @('medida', $Tokens))) {
            $salida = Join-Path $D "$nom-$($par[0]).txt"
            foreach ($intento in 1..4) {
                $a = @('red', 'generar', '--plan', $plan, '--prompt', "`"$Prompt`"", '--tokens', $par[1], '--formato', 'f32', '--hilos', 4, '--clave', $ClaveCoord) + $fa + $mmapPc
                if ($ArgsCoord) { $a += $ArgsCoord.Split(' ') }
                $p = Start-Process $DeiLocal -ArgumentList $a -RedirectStandardOutput $salida -RedirectStandardError "$salida.err" -NoNewWindow -PassThru
                if (-not $p.WaitForExit($LimiteMin * 60000)) { Log "$nom $($par[0]) PASO EL LIMITE"; Stop-Process -Id $p.Id -Force -EA 0; break }
                $ok = (Get-Content $salida -Raw) -match '"formato"'
                if ($ok) { break }
                Copy-Item "$salida.err" "$salida.intento$intento.err" -Force
                $err = Get-Content "$salida.err" -Raw
                if ($intento -eq 1) { Log "PRIMER_INTENTO_FALLO $nom $($par[0])" }
                if ($err -match 'no addresses for peer|failed to open stream|conexion directa') { Log "$nom $($par[0]) intento ${intento}: fallo de conexion, reintento (stderr en .intento$intento.err)"; continue }
                if ($mmapPc.Count -eq 0) { $mmapPc = @('--mmap'); Log "$nom $($par[0]) intento ${intento}: fallo no de red (RAM libre PC $(Ram-Pc) GB); reintento con --mmap en la PC"; continue }
                break
            }
        }
    } finally { Para-Nodo }
}
$ScriptSola = @'
param([string]$Cfg, [string]$Dir, [string]$Modelo, [int]$Tok, [string]$Dei, [string]$Srv)
$ErrorActionPreference = 'Continue'
$prompt = '__PROMPT__'
New-Item -ItemType Directory -Force $Dir | Out-Null
if ($Cfg -eq 'dei') {
    foreach ($par in @(@('calentamiento', 32), @('medida', $Tok))) {
        Start-Process $Dei -ArgumentList "generar $Modelo --prompt `"$prompt`" --tokens $($par[1]) --hilos 6 --sin-repack" -RedirectStandardOutput "$Dir\$($par[0]).txt" -RedirectStandardError "$Dir\$($par[0]).err" -NoNewWindow -Wait
    }
} else {
    $sp = Start-Process $Srv -ArgumentList "-m $Modelo -t 6 -c 2048 -np 1 --port 8090 --no-repack" -RedirectStandardOutput "$Dir\server.out" -RedirectStandardError "$Dir\server.err" -NoNewWindow -PassThru
    $ok = $false
    for ($s = 0; $s -lt 1500; $s += 5) {
        Start-Sleep 5
        if ($sp.HasExited) { break }
        if ((& curl.exe -s -m 4 -o NUL -w '%{http_code}' http://127.0.0.1:8090/health) -eq '200') { $ok = $true; break }
    }
    if ($ok) {
        foreach ($par in @(@('calentamiento', 32), @('medida', $Tok))) {
            $cuerpo = "$Dir\cuerpo-$($par[0]).json"
            [IO.File]::WriteAllText($cuerpo, (@{ prompt = $prompt; n_predict = $par[1]; temperature = 0; top_k = 1; cache_prompt = $false } | ConvertTo-Json -Compress), (New-Object Text.UTF8Encoding($false)))
            & curl.exe -s -m 1800 -H 'Content-Type: application/json' --data-binary "@$cuerpo" -o "$Dir\$($par[0]).json" http://127.0.0.1:8090/completion
        }
    } else { 'sin-health' | Set-Content "$Dir\ERROR.txt" }
    if (-not $sp.HasExited) { Stop-Process -Id $sp.Id -Force }
}
Get-Process llama-server, dei* -EA 0 | Stop-Process -Force
'FIN' | Set-Content "$Dir\FIN.txt"
'@
function Corrida-S([string]$nom) {
    $nombreRem = "puerta-sola-$([IO.Path]::GetFileNameWithoutExtension($DeiRemoto)).ps1"
    $loc = Join-Path $D 'puerta-sola-remota.ps1'
    [IO.File]::WriteAllText($loc, $ScriptSola.Replace('__PROMPT__', $Prompt), $Utf8)
    & scp.exe -q @SshA $loc "dei@${Ip}:$($Dir.Replace('\','/'))/$nombreRem"
    $rd = "$Dir\puerta\$nom"
    Remoto "powershell -NoProfile -ExecutionPolicy Bypass -File $Dir\$nombreRem -Cfg $HerramientaSola -Dir $rd -Modelo $ModeloSola -Tok $Tokens -Dei $DeiRemoto -Srv $Srv"
    New-Item -ItemType Directory -Force (Join-Path $D $nom) | Out-Null
    & scp.exe -q -r @SshA "dei@${Ip}:$($rd.Replace('\','/'))/*" (Join-Path $D $nom)
    Log "$nom listo; en la remota: $(Mata-Remota)"
}

Log "inicio; configs=$Configs vueltas=$Vueltas tokens=$Tokens; dei PC $((Get-FileHash $DeiLocal).Hash); remota $((Remoto-Ps "(Get-FileHash $DeiRemoto).Hash") | Select-Object -First 1); procesos remota: $(Mata-Remota)"
try {
    foreach ($v in 1..$Vueltas) {
        foreach ($k in 0..($Lista.Count - 1)) {
            $c = $Lista[($k + $v - 1) % $Lista.Count]
            if ($Tope -and (Get-Date) -gt [datetime]$Tope) { Log "TOPE alcanzado: no arranco $c-v$v"; continue }
            $nom = "$c-v$v"
            Espera-Reposo $nom
            if ($c -like 'R*') { Corrida-R $c $nom } else { Corrida-S $nom }
            Log "fin $nom"
        }
    }
} finally {
    Log "fin; procesos en la remota: $(Mata-Remota); procesos dei/llama en la PC: $((Get-Process dei*,llama* -EA 0 | Measure-Object).Count)"
    'FIN' | Set-Content (Join-Path $D 'FIN.txt')
}
