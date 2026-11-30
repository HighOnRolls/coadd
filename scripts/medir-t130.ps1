# T1.30 (corre en la PC; lanzar con Start-Process). Fases: A (repartido), M1 (MELINA sola), PC (PC sola).
# A: coordinador PC capas 0-5 (precarga, 4 hilos) + nodo MELINA capas 6-35 (--mmap, 6 hilos); todo con --sin-repack.
param([ValidateSet('A','M1','PC')][string]$Fase, [string]$ShaMel = '', [int]$Reps = 3, [int]$Tokens = 129,
      [string]$Salida = 'D:\dev\dei\docs\reportes\T1.30-crudos', [int]$LimiteMin = 25)
$ErrorActionPreference = 'Continue'
$env:TEMP = 'D:\dev\tmp'
$Dei = 'D:\dev\cargo-target-t131\release\dei.exe'; $Ip = '192.168.1.166'
$Llave = 'C:\Users\Mateo\.ssh\dei_melina'; $R = 'C:\Users\dei\dei-nodo'
$SshA = @('-q', '-i', $Llave, '-o', 'BatchMode=yes', '-o', 'ServerAliveInterval=30')
$Utf8 = New-Object Text.UTF8Encoding($false)
$Vacio = 'D:\dev\tmp\vacio.txt'; [IO.File]::WriteAllText($Vacio, '')
$D = Join-Path $Salida $Fase; New-Item -ItemType Directory -Force $D | Out-Null
$Entero = 'D:/dev/modelos/gpt-oss-120b-MXFP4.gguf'
function Log($t) { Add-Content (Join-Path $D 'sesion.log') ("{0} {1}" -f (Get-Date -Format 's'), $t) }
function Remoto([string]$cmd) { & ssh.exe @SshA "dei@$Ip" $cmd }
function Remoto-Ps([string]$ps) { $c = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($ps)); & ssh.exe @SshA "dei@$Ip" "powershell -NoProfile -EncodedCommand $c" 2>$null }
function Mata-Melina { Remoto-Ps 'Get-Process dei,llama-bench -EA 0 | Stop-Process -Force; Start-Sleep 2; (Get-Process dei,llama-bench -EA 0 | Measure-Object).Count' }
function Inicia-Muestreo {
    Remoto-Ps "New-Item -ItemType Directory -Force $R\t130\$Fase | Out-Null"
    Remoto-Ps "Remove-Item $R\t130\$Fase\parar -EA 0"
    $script:mu = Start-Process ssh.exe -ArgumentList ($SshA + @("dei@$Ip", "powershell -NoProfile -ExecutionPolicy Bypass -File $R\t130-muestreo-melina.ps1 -Dir $R\t130\$Fase")) -RedirectStandardInput $Vacio -RedirectStandardOutput (Join-Path $D 'ssh-muestreo.out') -RedirectStandardError (Join-Path $D 'ssh-muestreo.err') -PassThru -WindowStyle Hidden
}
function Para-Muestreo {
    Remoto "cmd /c type nul > $R\t130\$Fase\parar"
    Start-Sleep 4
    & scp.exe @SshA "dei@${Ip}:C:/Users/dei/dei-nodo/t130/$Fase/ram.csv" (Join-Path $D 'ram-melina.csv')
    Stop-Process -Id $script:mu.Id -Force -EA 0
}
function Espera-Escucha($errf) {
    foreach ($i in 1..300) {
        if (Test-Path $errf) { $l = Get-Content $errf | Where-Object { $_ -like 'escuchando en *' } | Select-Object -First 1; if ($l) { return $l.Substring(14).Trim() } }
        Start-Sleep 1
    }
    throw "el nodo no dijo donde escucha ($errf)"
}
function Espera-Proceso($p, $nom) {
    if (-not $p.WaitForExit($LimiteMin * 60000)) { Log "$nom PASO EL LIMITE de $LimiteMin min, se mata"; Stop-Process -Id $p.Id -Force -EA 0; throw "$nom paso el limite" }
}
Log "inicio fase $Fase; dei.exe PC $((Get-FileHash $Dei).Hash.Substring(0,12)); MELINA dei-t130.exe $((Remoto-Ps "(Get-FileHash $R\dei-t130.exe).Hash") | Select-Object -First 1); procesos en MELINA: $(Mata-Melina)"
try {
    Inicia-Muestreo
    if ($Fase -eq 'A') {
        $n = 0
        while ($n -le $Reps) {
            $nom = if ($n -eq 0) { 'calentamiento' } else { "rep-$n" }
            $nerr = Join-Path $D "nodo-$nom.err"; Remove-Item $nerr -EA 0
            $ns = Start-Process ssh.exe -ArgumentList ($SshA + @("dei@$Ip", "cmd /c $R\dei-t130.exe nodo --escuchar /ip4/0.0.0.0/tcp/47001 --clave $R\nodo.key --hilos 6 --mmap --sin-repack --bloques $R\bloques-t130")) -RedirectStandardInput $Vacio -RedirectStandardOutput (Join-Path $D "nodo-$nom.out") -RedirectStandardError $nerr -PassThru -WindowStyle Hidden
            $dir = Espera-Escucha $nerr
            $plan = Join-Path $D 'plan.toml'
            [IO.File]::WriteAllText($plan, "modelo = '$Entero'`n[primer_bloque]`nruta = 'D:/dev/modelos/bloques-t130b/gptoss-0-5-sc.gguf'`nhasta = 5`n[[nodos]]`nmultiaddr = '$dir'`nruta = 'C:/Users/dei/dei-nodo/gptoss-6-35.gguf'`ndesde = 6`nhasta = 35`nsha256 = '$ShaMel'`n", $Utf8)
            # El coordinador falla a veces con 'failed to open stream' (ver reporte); se reintenta con el mismo nodo vivo.
            $intento = 0
            do {
                $intento++
                $t0 = Get-Date
                $p = Start-Process $Dei -ArgumentList @('red','generar','--plan',$plan,'--prompt','The','--tokens',$Tokens,'--formato','f32','--hilos',4,'--sin-repack','--clave','D:\dev\tmp\t130-coord.key') -RedirectStandardOutput (Join-Path $D "$nom.out.txt") -RedirectStandardError (Join-Path $D "$nom.out.txt.err") -NoNewWindow -PassThru
                Espera-Proceso $p $nom
                $fallo = (Get-Content (Join-Path $D "$nom.out.txt.err") -Raw) -match 'failed to open stream'
                if ($fallo) { Log "$nom intento ${intento}: failed to open stream"; Copy-Item (Join-Path $D "$nom.out.txt.err") (Join-Path $D "$nom.intento$intento.err") }
            } while ($fallo -and $intento -lt 4)
            $seg = ((Get-Date) - $t0).TotalSeconds
            Log "$nom tokens $Tokens $([math]::Round($seg,1)) s"
            Stop-Process -Id $ns.Id -Force -EA 0; Start-Sleep 2; Log "en MELINA tras matar el nodo: $(Mata-Melina)"
            if ($n -eq 0 -and $seg -gt 900) { $Reps = 2; $Tokens = 65; Log "calentamiento > 15 min: 2 corridas de 65 tokens" }
            $n++
        }
    }
    elseif ($Fase -eq 'M1') {
        $b = "$R\bin\llama-bench.exe"; $m = "$R\gpt-oss-120b-MXFP4.gguf"
        $t0 = Get-Date
        Remoto "$R\dei-t130.exe bloque medir --entero $m --tokens 32 --repeticiones 2 --sin-repack" > (Join-Path $D 'dei-bloque-medir.json') 2> (Join-Path $D 'dei-bloque-medir.err')
        Log "dei bloque medir $([math]::Round(((Get-Date)-$t0).TotalSeconds,1)) s"
        $t0 = Get-Date
        Remoto "$b -m $m -p 0 -n 32 -r 2 -t 6 -lm mmap --repack 0 -o json" > (Join-Path $D 'llama-bench.json') 2> (Join-Path $D 'llama-bench.err')
        Log "llama-bench $([math]::Round(((Get-Date)-$t0).TotalSeconds,1)) s"
    }
    else {
        $t0 = Get-Date
        $p = Start-Process 'D:\dev\llamacpp-oficial\b12609\llama-bench.exe' -ArgumentList '-m',$Entero,'-p','0','-n','16','-r','1','-t','4','-lm','mmap','--repack','0','-o','json' -RedirectStandardOutput (Join-Path $D 'llama-bench.json') -RedirectStandardError (Join-Path $D 'llama-bench.err') -NoNewWindow -PassThru
        Espera-Proceso $p 'llama-bench PC'
        Log "llama-bench PC $([math]::Round(((Get-Date)-$t0).TotalSeconds,1)) s"
    }
} finally {
    Para-Muestreo
    Log "fin; en MELINA: $(Mata-Melina)"
    'FIN' | Set-Content (Join-Path $D 'FIN.txt')
}
