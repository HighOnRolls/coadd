# T1.36 (corre en la PC; lanzar con Start-Process). Puerta de gpt-oss-120b en una sola sesion:
# R (repartido PC 0-5 + MELINA 6-35), S1 (llama-server solo), S2 (DEI solo); 3 vueltas con orden rotado. 128 tok, calentamiento 32.
# Solo ASCII. Nada en paralelo: sin muestreadores.
param([string]$Salida = 'D:\dev\dei\docs\reportes\T1.36-crudos', [int]$LimiteMin = 15)
$ErrorActionPreference = 'Continue'
$env:TEMP = 'D:\dev\tmp'
$Dei = 'D:\dev\cargo-target\release\dei.exe'; $Ip = '192.168.1.166'
$Llave = 'C:\Users\Mateo\.ssh\dei_melina'; $R = 'C:\Users\dei\dei-nodo'
$SshA = @('-q', '-i', $Llave, '-o', 'BatchMode=yes', '-o', 'ServerAliveInterval=30')
$Utf8 = New-Object Text.UTF8Encoding($false)
$Vacio = 'D:\dev\tmp\vacio.txt'; [IO.File]::WriteAllText($Vacio, '')
$D = $Salida; New-Item -ItemType Directory -Force $D | Out-Null
$Prompt = 'Write a very long story about a dragon and a train journey. The dragon is old and tired, the train crosses the mountains at night, and the passengers slowly discover who the dragon really is. Keep writing at least 600 words.'
function Log($t) { Add-Content (Join-Path $D 'sesion.log') ("{0} {1}" -f (Get-Date -Format 's'), $t) }
function Remoto([string]$cmd) { & ssh.exe -n @SshA "dei@$Ip" $cmd }
function Remoto-Ps([string]$ps) { $c = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($ps)); & ssh.exe -n @SshA "dei@$Ip" "powershell -NoProfile -EncodedCommand $c" 2>$null }
function Mata-Melina { Remoto-Ps 'Get-Process dei*,llama* -EA 0 | Stop-Process -Force; Start-Sleep 2; (Get-Process dei*,llama* -EA 0 | Measure-Object).Count' }
function Estado-Melina {
    $ps = '$c=(Get-Counter ''\Procesador(_Total)\% de tiempo de procesador'' -SampleInterval 1 -MaxSamples 3).CounterSamples | Measure-Object CookedValue -Average; Add-Type -AssemblyName Microsoft.VisualBasic; $ci=New-Object Microsoft.VisualBasic.Devices.ComputerInfo; "cpu_pct={0:F1} ram_libre_gb={1:F2} procesos_dei_llama={2}" -f $c.Average, ($ci.AvailablePhysicalMemory/1GB), (Get-Process dei*,llama* -EA 0 | Measure-Object).Count'
    return ((Remoto-Ps $ps) -join ' ')
}
function Espera-Escucha($errf) {
    foreach ($i in 1..300) {
        if (Test-Path $errf) { $l = Get-Content $errf | Where-Object { $_ -like 'escuchando en *' } | Select-Object -First 1; if ($l) { return $l.Substring(14).Trim() } }
        Start-Sleep 1
    }
    throw "el nodo no dijo donde escucha ($errf)"
}
function Inicia-Nodo([string]$nom) {
    $nerr = Join-Path $D "nodo-$nom.err"; Remove-Item $nerr -EA 0
    $script:ns = Start-Process ssh.exe -ArgumentList ($SshA + @("dei@$Ip", "cmd /c $R\dei-t135.exe nodo --escuchar /ip4/0.0.0.0/tcp/47001 --clave $R\nodo.key --hilos 6 --mmap --sin-repack --bloques $R\bloques-t130")) -RedirectStandardInput $Vacio -RedirectStandardOutput (Join-Path $D "nodo-$nom.out") -RedirectStandardError $nerr -PassThru -WindowStyle Hidden
    return (Espera-Escucha $nerr)
}
function Para-Nodo { Stop-Process -Id $script:ns.Id -Force -EA 0; Start-Sleep 2; Log "en MELINA tras matar el nodo: $(Mata-Melina)" }

function Corrida-R([string]$nom) {
    $dir = Inicia-Nodo $nom
    $plan = Join-Path $D 'plan-g.toml'
    [IO.File]::WriteAllText($plan, "modelo = 'D:/dev/modelos/gpt-oss-120b-MXFP4.gguf'`n[primer_bloque]`nruta = 'D:/dev/modelos/bloques-t130b/gptoss-0-5-sc.gguf'`nhasta = 5`n[[nodos]]`nmultiaddr = '$dir'`nruta = 'C:/Users/dei/dei-nodo/gptoss-6-35.gguf'`ndesde = 6`nhasta = 35`nsha256 = 'b353304eb26916aa3babf3f4d676d4f589e5b77c259830b178452041db832c5d'`n", $Utf8)
    try {
        foreach ($par in @(@('calentamiento', 32), @('medida', 128))) {
            $salida = Join-Path $D "$nom-$($par[0]).txt"
            foreach ($intento in 1..4) {
                $p = Start-Process $Dei -ArgumentList @('red','generar','--plan',$plan,'--prompt',"`"$Prompt`"",'--tokens',$par[1],'--formato','f32','--hilos',4,'--sin-repack','--clave','D:\dev\tmp\t130-coord.key') -RedirectStandardOutput $salida -RedirectStandardError "$salida.err" -NoNewWindow -PassThru
                if (-not $p.WaitForExit($LimiteMin * 60000)) { Log "$nom $($par[0]) PASO EL LIMITE"; Stop-Process -Id $p.Id -Force -EA 0; break }
                if ((Get-Content "$salida.err" -Raw) -match 'failed to open stream|no addresses for peer') { Log "$nom $($par[0]) intento ${intento}: fallo de conexion, reintento"; continue }
                break
            }
        }
    } finally { Para-Nodo }
}
function Corrida-S([string]$cfg, [string]$nom) {
    Remoto "powershell -NoProfile -ExecutionPolicy Bypass -File $R\t136-sola-melina.ps1 -Cfg $cfg -Dir $R\t136\$nom"
    New-Item -ItemType Directory -Force (Join-Path $D $nom) | Out-Null
    & scp.exe -q -r @SshA "dei@${Ip}:C:/Users/dei/dei-nodo/t136/$nom/*" (Join-Path $D $nom)
    Log "$nom listo; en MELINA: $(Mata-Melina)"
}

Log "inicio; dei.exe PC $((Get-FileHash $Dei).Hash.Substring(0,12)); MELINA dei-t135.exe $((Remoto-Ps "(Get-FileHash $R\dei-t135.exe).Hash") | Select-Object -First 1); procesos en MELINA: $(Mata-Melina)"
try {
    $ordenes = @(@('R','S1','S2'), @('S1','S2','R'), @('S2','R','S1'))
    foreach ($v in 1..3) {
        foreach ($c in $ordenes[$v - 1]) {
            $nom = "$c-v$v"
            Log "antes de $nom : $(Estado-Melina)"
            switch ($c) { 'R' { Corrida-R $nom } 'S1' { Corrida-S 'srv' $nom } 'S2' { Corrida-S 'dei' $nom } }
            Log "fin $nom"
        }
    }
} finally {
    Log "fin; en MELINA: $(Mata-Melina)"
    'FIN' | Set-Content (Join-Path $D 'FIN.txt')
}
