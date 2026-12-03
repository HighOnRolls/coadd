# T2.10 - Bateria de mediciones (corre en la PC; lanzar con Start-Process). Solo ASCII. Nada en paralelo.
# Una sesion por modelo: 3 vueltas, orden rotado (la vuelta v empieza en la posicion (v-1) mod n), calentamiento de 32 tokens descartado.
# Antes de cada configuracion que usa el relay, se reinicia el relay de la PC (misma clave, limites altos).
# Uso: powershell -File scripts\medir-t210.ps1 -Modelo gptoss|q6 -Configs 'S-MEL,S-SRV,R2-SRV,R3' -Salida <carpeta> [-Vueltas 3] [-Tope fecha]
param(
    [Parameter(Mandatory)][ValidateSet('q6', 'gptoss')][string]$Modelo, [Parameter(Mandatory)][string]$Configs, [Parameter(Mandatory)][string]$Salida,
    [int]$Vueltas = 3, [string]$Tope = '', [int]$LimiteMin = 40, [string]$ShaS720 = '', [string]$ShaS735 = '', [string]$ShaM2135 = ''
)
$ErrorActionPreference = 'Continue'
$env:TEMP = 'D:\dev\tmp'
$Utf8 = New-Object Text.UTF8Encoding($false)
$KM = 'C:\Users\Mateo\.ssh\dei_melina'; $IpM = '192.168.1.166'
$KS = 'D:\dev\dei-resultados\opus\hetzner_ed25519'; $IpS = '5.222.78.18'
$SshM = @('-q', '-i', $KM, '-o', 'BatchMode=yes', '-o', 'ServerAliveInterval=30')
$SshS = @('-q', '-i', $KS, '-o', 'BatchMode=yes', '-o', 'ServerAliveInterval=30')
$DeiPc = 'D:\dev\dei-resultados\fase2\dei.exe'
$RelayKey = 'D:\dev\dei-resultados\fase2\relay.key'
$PeerRelay = '12D3KooWGSfyM4LKFvTg9n2YSyUpz4n7SkpfVUeU9EE2GXdBHn1e'
$PeerMel = '12D3KooWK3iDt9iAuEBESrpQagXbMF4UPvqR8LCnDfVAP5BtMcDy'
$PeerSrv = '12D3KooWDkKBiqvXnFHdahfsFEDKxNPLEhircasw1Aqa7u1WHehU'
$RelayLan = "/ip4/192.168.1.85/tcp/4001/p2p/$PeerRelay"
$RelayPub = "/ip4/203.0.113.10/tcp/4001/p2p/$PeerRelay"
$RemM = 'C:\Users\dei\dei-nodo'; $DeiM = "$RemM\fase2\dei.exe"; $KeyM = "$RemM\fase2\melina.key"
$BaseS = '/root/dei-fase2'
$Prompt = 'Write a very long story about a dragon and a train journey. The dragon is old and tired, the train crosses the mountains at night, and the passengers slowly discover who the dragon really is. Keep writing at least 600 words.'
$D = $Salida; New-Item -ItemType Directory -Force $D | Out-Null
$Vacio = 'D:\dev\tmp\vacio.txt'; [IO.File]::WriteAllText($Vacio, '')
if ($Modelo -eq 'q6') { $Tokens = 256; $Hilos = 4; $SinRepack = ''; $Mod = 'D:/dev/modelos/Qwen3-30B-A3B-Q6_K.gguf'; $ModM = "$RemM\Qwen3-30B-A3B-Q6_K.gguf"; $ModS = "$BaseS/modelos/Qwen3-30B-A3B-Q6_K.gguf" }
else { $Tokens = 128; $Hilos = 4; $SinRepack = '--sin-repack'; $Mod = 'D:/dev/modelos/gpt-oss-120b-MXFP4.gguf'; $ModM = "$RemM\gpt-oss-120b-MXFP4.gguf"; $ModS = "$BaseS/gptoss/gpt-oss-120b-MXFP4.gguf" }
$Lista = $Configs.Split(',')
function Log($t) { Add-Content (Join-Path $D 'sesion.log') ("{0} {1}" -f (Get-Date -Format 's'), $t) }
function RemM([string]$cmd) { & ssh.exe -n @SshM "dei@$IpM" $cmd }
function RemM-Ps([string]$ps) { $c = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($ps)); & ssh.exe -n @SshM "dei@$IpM" "powershell -NoProfile -EncodedCommand $c" 2>$null }
function RemS([string]$cmd) { & ssh.exe -n @SshS "root@$IpS" $cmd }
function Mata-M { RemM-Ps 'Get-Process dei*,llama* -EA 0 | Stop-Process -Force; Start-Sleep 2; (Get-Process dei*,llama* -EA 0 | Measure-Object).Count' }
function Mata-S { RemS "pkill -x dei; pkill -x llama-server; sleep 2; pgrep -x dei | wc -l" }
function Estado-M { (RemM-Ps '$c=(Get-Counter ''\Procesador(_Total)\% de tiempo de procesador'' -SampleInterval 1 -MaxSamples 3).CounterSamples | Measure-Object CookedValue -Average; Add-Type -AssemblyName Microsoft.VisualBasic; $ci=New-Object Microsoft.VisualBasic.Devices.ComputerInfo; "{0:F1} {1:F2}" -f $c.Average, ($ci.AvailablePhysicalMemory/1GB)') -join ' ' }
function Estado-S { (RemS "echo cpu_load: `$(cut -d' ' -f1 /proc/loadavg) ram_disp_gb: `$(free -g | awk '/Mem/{print `$7}')") -join ' ' }
function Ram-Pc { Add-Type -AssemblyName Microsoft.VisualBasic; '{0:F2}' -f ((New-Object Microsoft.VisualBasic.Devices.ComputerInfo).AvailablePhysicalMemory / 1GB) }
function Espera-Linea([string]$f, [string]$patron, [int]$seg) {
    foreach ($i in 1..$seg) {
        if (Test-Path $f) { $l = Get-Content $f | Where-Object { $_ -like $patron } | Select-Object -First 1; if ($l) { return $l } }
        Start-Sleep 1
    }
    throw "no aparecio '$patron' en $f"
}
function Reinicia-Relay([string]$nom) {
    Get-CimInstance Win32_Process -Filter "Name='dei.exe'" | Where-Object { $_.CommandLine -match ' relay ' } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -EA 0 }
    Start-Sleep 2
    $e = Join-Path $D "relay-$nom.err"; Remove-Item $e -EA 0
    $script:relay = Start-Process $DeiPc -ArgumentList @('relay', '--escuchar', '/ip4/0.0.0.0/tcp/4001', '--clave', $RelayKey, '--max-circuito-bytes', '1099511627776', '--max-circuito-seg', '36000', '--max-circuitos', '128', '--max-circuitos-por-par', '64') -RedirectStandardOutput (Join-Path $D "relay-$nom.out") -RedirectStandardError $e -NoNewWindow -PassThru
    Espera-Linea $e 'escuchando en *' 30 | Out-Null
    Log "relay reiniciado ($nom) pid $($script:relay.Id)"
}
function Nodo-M([string]$nom, [string]$modo) {
    $e = Join-Path $D "nodo-mel-$nom.err"; Remove-Item $e -EA 0
    $dest = if ($modo -eq 'lan') { "--escuchar /ip4/0.0.0.0/tcp/47001" } else { "--relay $RelayLan" }
    $script:nm = Start-Process ssh.exe -ArgumentList ($SshM + @("dei@$IpM", "cmd /c $DeiM nodo $dest --clave $KeyM --hilos 6 --mmap $SinRepack")) -RedirectStandardInput $Vacio -RedirectStandardOutput (Join-Path $D "nodo-mel-$nom.out") -RedirectStandardError $e -PassThru -WindowStyle Hidden
    $l = if ($modo -eq 'lan') { Espera-Linea $e 'escuchando en *' 300 } else { Espera-Linea $e '*p2p-circuit*' 300 }
    if ($modo -eq 'lan') { return $l.Substring(14).Trim() }
}
function Para-M { if ($script:nm) { Stop-Process -Id $script:nm.Id -Force -EA 0 }; Start-Sleep 2; Log "en MELINA tras parar el nodo: $(Mata-M)" }
function Nodo-S([string]$nom) {
    $e = Join-Path $D "nodo-srv-$nom.err"; Remove-Item $e -EA 0
    $cmd = "pkill -x dei; sleep 1; cd $BaseS; : > nodo.log; setsid nohup $BaseS/bin/dei nodo --relay $RelayPub --clave $BaseS/servidor.key --mmap --hilos 8 $SinRepack > nodo.out 2> nodo.log < /dev/null & echo `$! > $BaseS/nodo.pid; for i in `$(seq 1 120); do grep -q p2p-circuit nodo.log && echo LISTO && exit 0; sleep 1; done; echo NOLISTO; tail -5 nodo.log"
    $r = (RemS $cmd) -join ' '
    Set-Content $e $r
    if ($r -notmatch 'LISTO' -or $r -match 'NOLISTO') { throw "nodo del servidor no quedo listo: $r" }
}
function Para-S { Log "en el servidor tras parar el nodo: $(Mata-S)"; & scp.exe -q @SshS "root@${IpS}:$BaseS/nodo.log" (Join-Path $D "nodo-srv-$($script:nomAct).log") }
function Plan-Texto([string]$cfg, [string]$dirLan) {
    $pm = "'$RelayLan/p2p-circuit/p2p/$PeerMel'"; $ps = "'$RelayLan/p2p-circuit/p2p/$PeerSrv'"
    if ($Modelo -eq 'q6') {
        $pb = "[primer_bloque]`nruta = 'D:/dev/modelos/bloques/qwen6-0-17-sc.gguf'`nhasta = 17`n"
        $n18 = "ruta = '@'`ndesde = 18`nhasta = 47`nsha256 = '6156304eb5a2c01d8c930646c68494f6694053b9115bdfbd2cfe27d8358ef014'`n"
        switch ($cfg) {
            'R-MEL' { return "modelo = '$Mod'`n$pb[[nodos]]`nmultiaddr = '$dirLan'`n" + $n18.Replace('@', 'C:/Users/dei/dei-nodo/qwen6-18-47.gguf') }
            'R-SRV' { return "modelo = '$Mod'`n$pb[[nodos]]`nmultiaddr = $ps`n" + $n18.Replace('@', "$BaseS/bloques/q6-18-47.gguf") }
            'R3' { return "modelo = '$Mod'`n$pb[[nodos]]`nmultiaddr = $pm`nruta = 'C:/Users/dei/dei-nodo/fase2/q6-18-35.gguf'`ndesde = 18`nhasta = 35`nsha256 = 'ed27c1cfa524cd09a7f3b03ccf9e37948455623addc8aa0edceb7d763ad1fee1'`n[[nodos]]`nmultiaddr = $ps`nruta = '$BaseS/bloques/q6-36-47.gguf'`ndesde = 36`nhasta = 47`nsha256 = '200714605458a7f34f5244503c4ebe8fe570257d7546f57937031f6567d34185'`n" }
        }
    } else {
        $pb = "[primer_bloque]`nruta = 'D:/dev/modelos/bloques-t130b/gptoss-0-6-sc.gguf'`nhasta = 6`n"
        switch ($cfg) {
            'R2-SRV' { return "modelo = '$Mod'`n$pb[[nodos]]`nmultiaddr = $ps`nruta = '$BaseS/gptoss/gptoss-7-35.gguf'`ndesde = 7`nhasta = 35`nsha256 = '$ShaS735'`n" }
            'R3' { return "modelo = '$Mod'`n$pb[[nodos]]`nmultiaddr = $ps`nruta = '$BaseS/gptoss/gptoss-7-20.gguf'`ndesde = 7`nhasta = 20`nsha256 = '$ShaS720'`n[[nodos]]`nmultiaddr = $pm`nruta = 'C:/Users/dei/dei-nodo/gptoss-21-35.gguf'`ndesde = 21`nhasta = 35`nsha256 = '$ShaM2135'`n" }
        }
    }
    throw "config sin plan: $cfg"
}
function Corrida-R([string]$cfg, [string]$nom) {
    $script:nomAct = $nom
    $usaRelay = $cfg -ne 'R-MEL'
    $dirLan = ''
    try {
        if ($usaRelay) { Reinicia-Relay $nom }
        if ($cfg -in 'R-MEL') { $dirLan = Nodo-M $nom 'lan' }
        if ($cfg -in 'R3') { Nodo-M $nom 'relay' | Out-Null }
        if ($cfg -in 'R-SRV', 'R2-SRV', 'R3') { Nodo-S $nom }
        $plan = Join-Path $D "plan-$nom.toml"
        [IO.File]::WriteAllText($plan, (Plan-Texto $cfg $dirLan), $Utf8)
        foreach ($par in @(@('calentamiento', 32), @('medida', $Tokens))) {
            $salida = Join-Path $D "$nom-$($par[0]).txt"
            foreach ($intento in 1..3) {
                $a = @('red', 'generar', '--plan', $plan, '--prompt', "`"$Prompt`"", '--tokens', $par[1], '--formato', 'f32', '--hilos', $Hilos, '--clave', 'D:\dev\tmp\t210-coord.key')
                if ($SinRepack) { $a += $SinRepack }
                $p = Start-Process $DeiPc -ArgumentList $a -RedirectStandardOutput $salida -RedirectStandardError "$salida.err" -NoNewWindow -PassThru
                if (-not $p.WaitForExit($LimiteMin * 60000)) { Log "$nom $($par[0]) PASO EL LIMITE"; Stop-Process -Id $p.Id -Force -EA 0; break }
                if ((Get-Content $salida -Raw) -match '"formato"') { break }
                Copy-Item "$salida.err" "$salida.intento$intento.err" -Force
                Log "$nom $($par[0]) intento $intento sin JSON (stderr en .intento$intento.err)"
            }
        }
    } catch { Log "$nom ERROR: $_" }
    finally {
        if ($cfg -in 'R-MEL', 'R3') { Para-M }
        if ($cfg -in 'R-SRV', 'R2-SRV', 'R3') { Para-S }
        if ($script:relay) { Stop-Process -Id $script:relay.Id -Force -EA 0; $script:relay = $null }
    }
}
$ScriptSolaM = @'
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
function Corrida-S-MEL([string]$nom) {
    $herr = if ($Modelo -eq 'q6') { 'dei' } else { 'srv' }
    $loc = Join-Path $D 'sola-melina.ps1'
    [IO.File]::WriteAllText($loc, $ScriptSolaM.Replace('__PROMPT__', $Prompt), $Utf8)
    & scp.exe -q @SshM $loc "dei@${IpM}:C:/Users/dei/dei-nodo/sola-t210.ps1"
    $rd = "$RemM\t210\$Modelo-$nom"
    RemM "cmd /c rmdir /s /q $rd"
    RemM "powershell -NoProfile -ExecutionPolicy Bypass -File $RemM\sola-t210.ps1 -Cfg $herr -Dir $rd -Modelo $ModM -Tok $Tokens -Dei $RemM\dei-t139.exe -Srv $RemM\srv\llama-server.exe"
    New-Item -ItemType Directory -Force (Join-Path $D $nom) | Out-Null
    & scp.exe -q -r @SshM "dei@${IpM}:$($rd.Replace('\','/'))/*" (Join-Path $D $nom)
    Log "$nom listo; en MELINA: $(Mata-M)"
}
function Corrida-S-SRV([string]$nom) {
    $d = Join-Path $D $nom; New-Item -ItemType Directory -Force $d | Out-Null
    foreach ($par in @(@('calentamiento', 32), @('medida', $Tokens))) {
        $o = Join-Path $d "$($par[0]).txt"
        $r = Start-Process ssh.exe -ArgumentList ($SshS + @("root@$IpS", "$BaseS/bin/dei generar $ModS --prompt '$Prompt' --tokens $($par[1]) --hilos 8 --sin-repack")) -RedirectStandardInput $Vacio -RedirectStandardOutput $o -RedirectStandardError (Join-Path $d "$($par[0]).err") -NoNewWindow -PassThru
        if (-not $r.WaitForExit($LimiteMin * 60000)) { Log "$nom $($par[0]) PASO EL LIMITE"; Stop-Process -Id $r.Id -Force -EA 0; Mata-S | Out-Null }
    }
    Log "$nom listo; en el servidor: $(Mata-S)"
}
function Espera-Reposo([string]$nom) {
    foreach ($i in 1..6) {
        $e = Estado-M; Log "antes de $nom (MELINA cpu% ram_libre_gb): $e | servidor: $(Estado-S) | RAM libre PC GB: $(Ram-Pc)"
        $cpu = 0; [double]::TryParse(($e -split ' ')[0].Replace(',', '.'), [Globalization.NumberStyles]::Float, [Globalization.CultureInfo]::InvariantCulture, [ref]$cpu) | Out-Null
        if ($cpu -le 25) { return }
        Log "CPU de fondo de MELINA $cpu > 25; espero 30 s"; Start-Sleep 30
    }
}
Log "inicio $Modelo; configs=$Configs vueltas=$Vueltas tokens=$Tokens; dei PC $((Get-FileHash $DeiPc).Hash); MELINA fase2\dei.exe $((RemM-Ps "(Get-FileHash $DeiM).Hash") | Select-Object -First 1); procesos MELINA: $(Mata-M); servidor: $(Mata-S)"
try {
    foreach ($v in 1..$Vueltas) {
        foreach ($k in 0..($Lista.Count - 1)) {
            $c = $Lista[($k + $v - 1) % $Lista.Count]
            if ($Tope -and (Get-Date) -gt [datetime]$Tope) { Log "TOPE alcanzado: no arranco $c-v$v"; continue }
            $nom = "$c-v$v"
            Espera-Reposo $nom
            switch ($c) { 'S-MEL' { Corrida-S-MEL $nom } 'S-SRV' { Corrida-S-SRV $nom } default { Corrida-R $c $nom } }
            Log "fin $nom"
        }
    }
} finally {
    Get-CimInstance Win32_Process -Filter "Name='dei.exe'" | Where-Object { $_.CommandLine -match ' relay ' } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -EA 0 }
    Log "fin $Modelo; procesos MELINA: $(Mata-M); servidor: $(Mata-S); dei/llama en la PC: $((Get-Process dei*,llama* -EA 0 | Measure-Object).Count)"
    'FIN' | Set-Content (Join-Path $D 'FIN.txt')
}
