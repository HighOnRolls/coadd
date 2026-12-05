# E3c (corre en la PC; lanzar con Start-Process). gpt-oss-120b PC 0-6 + MELINA 7-35, nodo con y sin --lote-expertos.
# Cada ronda = un nodo nuevo + 5 pedidos de 128 tokens (el 1.o es el calentamiento de la ronda). Orden de las rondas en -Orden.
# Entre pedidos (nunca durante) se toman dos fotos remotas: bytes leidos del disco (contador acumulado) y working set del nodo.
# Nada corre en paralelo con la medida. Solo ASCII.
param(
    [Parameter(Mandatory)][string]$Plan, [Parameter(Mandatory)][string]$Salida, [Parameter(Mandatory)][string]$Sha7,
    [string]$Orden = 'sin,con,con,sin,sin,con', [int]$Pedidos = 5, [int]$Tokens = 128, [string]$Tope = '',
    [string]$Ip = '192.168.1.166', [string]$Llave = 'C:\Users\Mateo\.ssh\dei_melina',
    [string]$DeiLocal = 'D:\dev\cargo-target-f3\release\dei.exe', [string]$DeiRemoto = 'C:\Users\dei\dei-nodo\dei-E3c.exe',
    [string]$ClaveCoord = 'D:\dev\tmp\e3c-coord.key', [double]$UmbralCpu = 25
)
$ErrorActionPreference = 'Continue'
$env:TEMP = 'D:\dev\tmp'
$SshA = @('-q', '-i', $Llave, '-o', 'BatchMode=yes', '-o', 'ServerAliveInterval=30')
$Utf8 = New-Object Text.UTF8Encoding($false)
$Vacio = 'D:\dev\tmp\vacio.txt'; [IO.File]::WriteAllText($Vacio, '')
$D = $Salida; New-Item -ItemType Directory -Force $D | Out-Null
$Dir = Split-Path $DeiRemoto
$Prompt = 'Write a very long story about a dragon and a train journey. The dragon is old and tired, the train crosses the mountains at night, and the passengers slowly discover who the dragon really is. Keep writing at least 600 words.'
function Log($t) { Add-Content (Join-Path $D 'sesion.log') ("{0} {1}" -f (Get-Date -Format 's'), $t) }
function Remoto-Ps([string]$ps) { $c = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($ps)); & ssh.exe -n @SshA "dei@$Ip" "powershell -NoProfile -EncodedCommand $c" 2>$null }
function Mata-Remota { Remoto-Ps 'Get-Process dei*,llama* -EA 0 | Stop-Process -Force; Start-Sleep 2; (Get-Process dei*,llama* -EA 0 | Measure-Object).Count' }
$Foto = '$c=New-Object Diagnostics.PerformanceCounter("PhysicalDisk","Disk Read Bytes/sec","_Total"); $p=Get-Process dei-E3c -EA 0 | Select-Object -First 1; Add-Type -AssemblyName Microsoft.VisualBasic; $ci=New-Object Microsoft.VisualBasic.Devices.ComputerInfo; "{0} {1} {2}" -f $c.RawValue, $(if($p){$p.WorkingSet64}else{0}), $ci.AvailablePhysicalMemory'
function Foto-Remota { return ((Remoto-Ps $Foto) -join ' ').Trim() }
function Cpu-Remota { $ps = '(Get-Counter ''\Procesador(_Total)\% de tiempo de procesador'' -SampleInterval 1 -MaxSamples 3).CounterSamples | Measure-Object CookedValue -Average | % { $_.Average }'; return ((Remoto-Ps $ps) -join ' ').Trim() }
function Espera-Reposo([string]$nom) {
    foreach ($i in 1..8) {
        $e = Cpu-Remota; Log "antes de $nom cpu% remota: $e"
        $cpu = 0; [double]::TryParse($e.Replace(',', '.'), [Globalization.NumberStyles]::Float, [Globalization.CultureInfo]::InvariantCulture, [ref]$cpu) | Out-Null
        if ($cpu -le $UmbralCpu) { return }
        Start-Sleep 30
    }
}
function Espera-Escucha($errf) {
    foreach ($i in 1..300) {
        if (Test-Path $errf) { $l = Get-Content $errf | Where-Object { $_ -like 'escuchando en *' } | Select-Object -First 1; if ($l) { return $l.Substring(14).Trim() } }
        Start-Sleep 1
    }
    throw "el nodo no dijo donde escucha ($errf)"
}
$ArgsNodo = "--hilos 6 --mmap --sin-repack"
Log "inicio orden=$Orden pedidos=$Pedidos tokens=$Tokens; dei PC $((Get-FileHash $DeiLocal).Hash); remota $((Remoto-Ps "(Get-FileHash $DeiRemoto).Hash") | Select-Object -First 1); procesos remota: $(Mata-Remota)"
'ronda,brazo,pedido,tps,disco_bytes,ws_bytes,ram_libre_bytes_antes,disco_bytes_antes,ws_bytes_antes' | Set-Content (Join-Path $D 'resumen.csv')
$n = 0
try {
    foreach ($brazo in $Orden.Split(',')) {
        $n++
        $nom = "r$n-$brazo"
        if ($Tope -and (Get-Date) -gt [datetime]$Tope) { Log "TOPE alcanzado: no arranco $nom"; continue }
        Espera-Reposo $nom
        $extra = switch ($brazo) { 'con' { '--lote-expertos' } 'sig' { '--lote-expertos --lote-siguiente' } default { '' } }
        $nerr = Join-Path $D "nodo-$nom.err"; Remove-Item $nerr -EA 0
        $ns = Start-Process ssh.exe -ArgumentList ($SshA + @("dei@$Ip", "cmd /c $DeiRemoto nodo --escuchar /ip4/0.0.0.0/tcp/47001 --clave $Dir\nodo.key $ArgsNodo $extra")) -RedirectStandardInput $Vacio -RedirectStandardOutput (Join-Path $D "nodo-$nom.out") -RedirectStandardError $nerr -PassThru -WindowStyle Hidden
        try {
            $dirNodo = Espera-Escucha $nerr
            $planf = Join-Path $D "plan-$nom.toml"
            $t = (Get-Content $Plan -Raw).Replace('{SHA7}', $Sha7) -replace '\{DIR\}', $dirNodo
            [IO.File]::WriteAllText($planf, $t, $Utf8)
            foreach ($q in 1..$Pedidos) {
                $f0 = Foto-Remota
                $salida = Join-Path $D "$nom-p$q.txt"
                $a = @('red', 'generar', '--plan', $planf, '--prompt', "`"$Prompt`"", '--tokens', $Tokens, '--formato', 'f32', '--hilos', 4, '--clave', $ClaveCoord, '--sin-repack')
                $p = Start-Process $DeiLocal -ArgumentList $a -RedirectStandardOutput $salida -RedirectStandardError "$salida.err" -NoNewWindow -PassThru
                if (-not $p.WaitForExit(25 * 60000)) { Log "$nom p$q PASO EL LIMITE"; Stop-Process -Id $p.Id -Force -EA 0 }
                $f1 = Foto-Remota
                $txt = Get-Content $salida -Raw
                $tps = ''
                if ($txt -match '"tps_generacion":\s*([0-9.eE+-]+)') { $tps = $Matches[1] }
                $a0 = $f0 -split ' '; $a1 = $f1 -split ' '
                "$n,$brazo,$q,$tps,$($a1[0]),$($a1[1]),$($a0[2]),$($a0[0]),$($a0[1])" | Add-Content (Join-Path $D 'resumen.csv')
                Log "$nom p$q tps=$tps disco_antes/despues=$($a0[0])/$($a1[0]) ws=$($a1[1])"
            }
        } finally {
            Stop-Process -Id $ns.Id -Force -EA 0; Start-Sleep 2
            Log "en la remota tras matar el nodo: $(Mata-Remota)"
        }
        Log "fin $nom"
    }
} finally {
    Log "fin; procesos en la remota: $(Mata-Remota); procesos dei/llama en la PC: $((Get-Process dei*,llama* -EA 0 | Measure-Object).Count)"
    'FIN' | Set-Content (Join-Path $D 'FIN.txt')
}
