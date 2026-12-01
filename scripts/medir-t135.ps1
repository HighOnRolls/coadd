# T1.35 (corre en la PC; lanzar con Start-Process). Fases:
#  A: puerta Q6 en una sola sesion: repartido T1.4c (servir + API, 256 tok) / MELINA sola DEI / MELINA sola llama-server, 3 vueltas intercaladas.
#  B: gpt-oss repartido PC 0-5 + MELINA 6-35 (--mmap --sin-repack), --prefetch-expertos 0/8/16/32 en el nodo, 2 vueltas de 128 tok.
# Solo ASCII. Nada en paralelo salvo, en B, los muestreadores de MELINA (pedidos por la spec).
param([ValidateSet('A','B')][string]$Fase, [string]$Salida = 'D:\dev\dei\docs\reportes\T1.35-crudos', [int]$Vueltas = 3, [int]$LimiteMin = 12)
$ErrorActionPreference = 'Continue'
$env:TEMP = 'D:\dev\tmp'
$Dei = 'D:\dev\cargo-target\release\dei.exe'; $Ip = '192.168.1.166'
$Llave = 'C:\Users\Mateo\.ssh\dei_melina'; $R = 'C:\Users\dei\dei-nodo'
$SshA = @('-q', '-i', $Llave, '-o', 'BatchMode=yes', '-o', 'ServerAliveInterval=30')
$Utf8 = New-Object Text.UTF8Encoding($false)
$Vacio = 'D:\dev\tmp\vacio.txt'; [IO.File]::WriteAllText($Vacio, '')
$D = Join-Path $Salida $Fase; New-Item -ItemType Directory -Force $D | Out-Null
$Prompt = 'Write a very long story about a dragon and a train journey. The dragon is old and tired, the train crosses the mountains at night, and the passengers slowly discover who the dragon really is. Keep writing at least 600 words.'
function Log($t) { Add-Content (Join-Path $D 'sesion.log') ("{0} {1}" -f (Get-Date -Format 's'), $t) }
function Remoto([string]$cmd) { & ssh.exe -n @SshA "dei@$Ip" $cmd }
function Remoto-Ps([string]$ps) { $c = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($ps)); & ssh.exe -n @SshA "dei@$Ip" "powershell -NoProfile -EncodedCommand $c" 2>$null }
function Mata-Melina { Remoto-Ps 'Get-Process dei*,llama* -EA 0 | Stop-Process -Force; Start-Sleep 2; (Get-Process dei*,llama* -EA 0 | Measure-Object).Count' }
function Espera-Escucha($errf) {
    foreach ($i in 1..300) {
        if (Test-Path $errf) { $l = Get-Content $errf | Where-Object { $_ -like 'escuchando en *' } | Select-Object -First 1; if ($l) { return $l.Substring(14).Trim() } }
        Start-Sleep 1
    }
    throw "el nodo no dijo donde escucha ($errf)"
}
function Inicia-Nodo([string]$nom, [string]$args2) {
    $nerr = Join-Path $D "nodo-$nom.err"; Remove-Item $nerr -EA 0
    $script:ns = Start-Process ssh.exe -ArgumentList ($SshA + @("dei@$Ip", "cmd /c $R\dei-t135.exe nodo --escuchar /ip4/0.0.0.0/tcp/47001 --clave $R\nodo.key $args2")) -RedirectStandardInput $Vacio -RedirectStandardOutput (Join-Path $D "nodo-$nom.out") -RedirectStandardError $nerr -PassThru -WindowStyle Hidden
    return (Espera-Escucha $nerr)
}
function Para-Nodo { Stop-Process -Id $script:ns.Id -Force -EA 0; Start-Sleep 2; Log "en MELINA tras matar el nodo: $(Mata-Melina)" }

function Corrida-A-Repartido([string]$nom) {
    $dir = Inicia-Nodo $nom '--hilos 6 --mmap'
    $plan = Join-Path $D 'plan-q6.toml'
    [IO.File]::WriteAllText($plan, "modelo = 'D:/dev/modelos/Qwen3-30B-A3B-Q6_K.gguf'`n[primer_bloque]`nruta = 'D:/dev/modelos/bloques/qwen6-0-17-sc.gguf'`nhasta = 17`n[[nodos]]`nmultiaddr = '$dir'`nruta = 'C:/Users/dei/dei-nodo/qwen6-18-47.gguf'`ndesde = 18`nhasta = 47`nsha256 = '6156304eb5a2c01d8c930646c68494f6694053b9115bdfbd2cfe27d8358ef014'`n", $Utf8)
    $cuerpo = Join-Path $D 'pedido-q6.json'
    [IO.File]::WriteAllText($cuerpo, (@{ messages = @(@{ role = 'user'; content = $Prompt }); max_tokens = 256; temperature = 0; stream = $true } | ConvertTo-Json -Compress -Depth 5), $Utf8)
    $srv = $null; $listo = $false
    try {
        foreach ($intento in 1..3) {
            $t0 = Get-Date
            $srv = Start-Process $Dei -ArgumentList @('red','servir','--plan',$plan,'--escuchar','127.0.0.1:8080','--formato','f32','--hilos',4,'--clave','D:\dev\tmp\t123-coord.key') -RedirectStandardOutput (Join-Path $D "servir-$nom.out") -RedirectStandardError (Join-Path $D "servir-$nom.err") -NoNewWindow -PassThru
            while (((Get-Date) - $t0).TotalMinutes -lt $LimiteMin) {
                if ((& curl.exe -s -m 5 -o NUL -w '%{http_code}' http://127.0.0.1:8080/health) -eq '200') { $listo = $true; break }
                if ($srv.HasExited) { break }
                Start-Sleep -Milliseconds 500
            }
            if ($listo) { break }
            Log "$nom servir intento ${intento} sin /health 200"; Stop-Process -Id $srv.Id -Force -EA 0; Start-Sleep 3
        }
        if (-not $listo) { throw "servir no arranco" }
        Log "$nom arranque $([math]::Round(((Get-Date) - $t0).TotalSeconds,1)) s"
        & python -I D:\dev\dei\scripts\api-tps-t18.py $cuerpo (Join-Path $D "$nom.json") | Set-Content (Join-Path $D "$nom.txt")
        Log "$nom : $(Get-Content (Join-Path $D "$nom.txt"))"
    } finally { if ($srv) { Stop-Process -Id $srv.Id -Force -EA 0 }; Para-Nodo }
}
function Corrida-A-Sola([string]$cfg, [string]$nom) {
    Remoto "powershell -NoProfile -ExecutionPolicy Bypass -File $R\t135-sola-melina.ps1 -Cfg $cfg -Dir $R\t135\A-$nom"
    New-Item -ItemType Directory -Force (Join-Path $D $nom) | Out-Null
    & scp.exe -q -r @SshA "dei@${Ip}:C:/Users/dei/dei-nodo/t135/A-$nom/*" (Join-Path $D $nom)
    Log "$nom listo; en MELINA: $(Mata-Melina)"
}

function Corrida-B([string]$nom, [int]$m, [string]$sha) {
    $sub = "$R\t135\B-$nom"
    Remoto-Ps "New-Item -ItemType Directory -Force $sub\c,$sub\r | Out-Null; Remove-Item $sub\c\parar,$sub\r\parar -EA 0"
    $m1 = Start-Process ssh.exe -ArgumentList ($SshA + @("dei@$Ip", "powershell -NoProfile -ExecutionPolicy Bypass -File $R\muestreo-t133.ps1 -Dir $sub\c")) -RedirectStandardInput $Vacio -RedirectStandardOutput (Join-Path $D "ssh-c-$nom.out") -RedirectStandardError (Join-Path $D "ssh-c-$nom.err") -PassThru -WindowStyle Hidden
    $m2 = Start-Process ssh.exe -ArgumentList ($SshA + @("dei@$Ip", "powershell -NoProfile -ExecutionPolicy Bypass -File $R\t130-muestreo-melina.ps1 -Dir $sub\r")) -RedirectStandardInput $Vacio -RedirectStandardOutput (Join-Path $D "ssh-r-$nom.out") -RedirectStandardError (Join-Path $D "ssh-r-$nom.err") -PassThru -WindowStyle Hidden
    Start-Sleep 4
    try {
        $dir = Inicia-Nodo $nom "--hilos 6 --mmap --sin-repack --prefetch-expertos $m --bloques $R\bloques-t130"
        $plan = Join-Path $D 'plan-g.toml'
        [IO.File]::WriteAllText($plan, "modelo = 'D:/dev/modelos/gpt-oss-120b-MXFP4.gguf'`n[primer_bloque]`nruta = 'D:/dev/modelos/bloques-t130b/gptoss-0-5-sc.gguf'`nhasta = 5`n[[nodos]]`nmultiaddr = '$dir'`nruta = 'C:/Users/dei/dei-nodo/gptoss-6-35.gguf'`ndesde = 6`nhasta = 35`nsha256 = '$sha'`n", $Utf8)
        foreach ($intento in 1..4) {
            $t0 = Get-Date
            $p = Start-Process $Dei -ArgumentList @('red','generar','--plan',$plan,'--prompt',"`"$Prompt`"",'--tokens',128,'--formato','f32','--hilos',4,'--sin-repack','--clave','D:\dev\tmp\t130-coord.key') -RedirectStandardOutput (Join-Path $D "$nom.out.txt") -RedirectStandardError (Join-Path $D "$nom.out.txt.err") -NoNewWindow -PassThru
            if (-not $p.WaitForExit($LimiteMin * 60000)) { Log "$nom PASO EL LIMITE"; Stop-Process -Id $p.Id -Force -EA 0; break }
            if ((Get-Content (Join-Path $D "$nom.out.txt.err") -Raw) -match 'failed to open stream') { Log "$nom intento ${intento}: failed to open stream"; continue }
            break
        }
        Log "$nom M=$m $([math]::Round(((Get-Date) - $t0).TotalSeconds,1)) s"
    } finally {
        Para-Nodo
        Remoto "cmd /c type nul > $sub\c\parar & type nul > $sub\r\parar"
        Start-Sleep 4
        New-Item -ItemType Directory -Force (Join-Path $D "mu-$nom") | Out-Null
        & scp.exe -q @SshA "dei@${Ip}:C:/Users/dei/dei-nodo/t135/B-$nom/c/contadores.csv" (Join-Path $D "mu-$nom\contadores.csv")
        & scp.exe -q @SshA "dei@${Ip}:C:/Users/dei/dei-nodo/t135/B-$nom/r/ram.csv" (Join-Path $D "mu-$nom\ram.csv")
        Stop-Process -Id $m1.Id, $m2.Id -Force -EA 0
    }
}

Log "inicio fase $Fase; dei.exe PC $((Get-FileHash $Dei).Hash.Substring(0,12)); MELINA dei-t135.exe $((Remoto-Ps "(Get-FileHash $R\dei-t135.exe).Hash") | Select-Object -First 1); procesos en MELINA: $(Mata-Melina)"
try {
    if ($Fase -eq 'A') {
        Corrida-A-Repartido 'rep-descartada'
        foreach ($v in 1..$Vueltas) {
            Corrida-A-Repartido "rep-v$v"
            Corrida-A-Sola 'dei' "dei-v$v"
            Corrida-A-Sola 'srv' "srv-v$v"
        }
    } else {
        $sha = 'b353304eb26916aa3babf3f4d676d4f589e5b77c259830b178452041db832c5d'
        Corrida-B 'M0-descartada' 0 $sha
        foreach ($v in 1..2) {
            $orden = if ($v % 2) { 0, 8, 16, 32 } else { 32, 16, 8, 0 }
            foreach ($m in $orden) { Corrida-B "M$m-v$v" $m $sha }
        }
    }
} finally {
    Log "fin; en MELINA: $(Mata-Melina)"
    'FIN' | Set-Content (Join-Path $D 'FIN.txt')
}
