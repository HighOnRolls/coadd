# E3d parte B (corre en la PC; lanzar con Start-Process). gpt-oss-120b PC 0-6 + MELINA 7-35, sin lote.
# Un nodo nuevo, 1 pedido de calentamiento + 3 de 128 tokens con texto real. En MELINA corre e3d-muestreador.ps1
# (contadores de disco y memoria cada 1 s, escritos al archivo en el momento). La PC anota su CPU cada 5 s y si hay cargo/rustc.
# Se mata solo por PID propio (nodo remoto y muestreador). Nada de Mata-por-nombre. Solo ASCII.
param(
    [Parameter(Mandatory)][string]$Plan, [Parameter(Mandatory)][string]$Salida, [Parameter(Mandatory)][string]$Sha7,
    [int]$Pedidos = 4, [int]$Tokens = 128,
    [string]$Ip = '192.168.1.166', [string]$Llave = 'C:\Users\Mateo\.ssh\dei_melina',
    [string]$DeiLocal = 'D:\dev\cargo-target-f3\release\dei.exe', [string]$DeiRemoto = 'C:\Users\dei\dei-nodo\dei-E3d.exe',
    [string]$ClaveCoord = 'D:\dev\tmp\e3d-coord.key', [string]$Muestreador = 'D:\dev\dei-par\scripts\e3d-muestreador.ps1'
)
$ErrorActionPreference = 'Continue'
$env:TEMP = 'D:\dev\tmp'
$SshA = @('-q', '-i', $Llave, '-o', 'BatchMode=yes', '-o', 'ServerAliveInterval=30')
$Utf8 = New-Object Text.UTF8Encoding($false)
$Vacio = 'D:\dev\tmp\vacio.txt'; [IO.File]::WriteAllText($Vacio, '')
$D = $Salida; New-Item -ItemType Directory -Force $D | Out-Null
$DirRemoto = Split-Path $DeiRemoto
$CsvRemoto = "$DirRemoto\e3d-contadores.csv"
$Prompt = 'Write a very long story about a dragon and a train journey. The dragon is old and tired, the train crosses the mountains at night, and the passengers slowly discover who the dragon really is. Keep writing at least 600 words.'
function Log($t) { Add-Content (Join-Path $D 'sesion.log') ("{0} {1}" -f (Get-Date -Format 's'), $t) }
function Remoto-Ps([string]$ps) { $c = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($ps)); & ssh.exe -n @SshA "dei@$Ip" "powershell -NoProfile -EncodedCommand $c" 2>$null }
function Ms-Remoto { return ((Remoto-Ps '[DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()') -join '').Trim() }
function Espera-Escucha($errf) {
    foreach ($i in 1..300) {
        if (Test-Path $errf) { $l = Get-Content $errf | Where-Object { $_ -like 'escuchando en *' } | Select-Object -First 1; if ($l) { return $l.Substring(14).Trim() } }
        Start-Sleep 1
    }
    throw "el nodo no dijo donde escucha ($errf)"
}
$CpuPc = New-Object Diagnostics.PerformanceCounter('Processor', '% Processor Time', '_Total'); [void]$CpuPc.NextValue()
$PidMuestreador = $null; $ns = $null
Log "inicio pedidos=$Pedidos tokens=$Tokens; dei PC $((Get-FileHash $DeiLocal).Hash); remota $((Remoto-Ps "(Get-FileHash $DeiRemoto).Hash") | Select-Object -First 1)"
'pedido,ini_ms_remoto,fin_ms_remoto,tps,cpu_pc_media,cpu_pc_max,muestras_cpu,con_cargo_o_rustc' | Set-Content (Join-Path $D 'ventanas.csv')
try {
    # muestreador desprendido en MELINA (su PID se anota para matarlo solo a el)
    # un proceso lanzado desde un ssh muere al cerrarse el ssh (y un Start-Process remoto tambien): el muestreador vive
    # mientras viva este ssh, que se mata por PID al final
    $ms = Start-Process ssh.exe -ArgumentList ($SshA + @("dei@$Ip", "powershell -NoProfile -ExecutionPolicy Bypass -File $DirRemoto\e3d-muestreador.ps1 -Salida $CsvRemoto -Segundos 3000")) -RedirectStandardInput $Vacio -RedirectStandardOutput (Join-Path $D 'muestreador.out') -RedirectStandardError (Join-Path $D 'muestreador.err') -PassThru -WindowStyle Hidden
    $PidMuestreador = $ms.Id
    Log "ssh del muestreador PID=$PidMuestreador"
    Start-Sleep 8
    $filas = ((Remoto-Ps "(Get-Content $CsvRemoto | Measure-Object -Line).Lines") -join '').Trim()
    Log "filas del muestreador tras 8 s: $filas"
    $nerr = Join-Path $D 'nodo.err'; Remove-Item $nerr -EA 0
    $ns = Start-Process ssh.exe -ArgumentList ($SshA + @("dei@$Ip", "cmd /c $DeiRemoto nodo --escuchar /ip4/0.0.0.0/tcp/47001 --clave $DirRemoto\nodo.key --hilos 6 --mmap --sin-repack")) -RedirectStandardInput $Vacio -RedirectStandardOutput (Join-Path $D 'nodo.out') -RedirectStandardError $nerr -PassThru -WindowStyle Hidden
    $dirNodo = Espera-Escucha $nerr
    $planf = Join-Path $D 'plan.toml'
    $t = (Get-Content $Plan -Raw).Replace('{SHA7}', $Sha7) -replace '\{DIR\}', $dirNodo
    [IO.File]::WriteAllText($planf, $t, $Utf8)
    foreach ($q in 1..$Pedidos) {
        $salida = Join-Path $D "p$q.txt"
        $a = @('red', 'generar', '--plan', $planf, '--prompt', "`"$Prompt`"", '--tokens', $Tokens, '--formato', 'f32', '--hilos', 4, '--clave', $ClaveCoord, '--sin-repack')
        $ini = Ms-Remoto
        $p = Start-Process $DeiLocal -ArgumentList $a -RedirectStandardOutput $salida -RedirectStandardError "$salida.err" -NoNewWindow -PassThru
        $cpus = @()
        $limite = (Get-Date).AddMinutes(25)
        while (-not $p.WaitForExit(5000)) {
            $cpus += $CpuPc.NextValue()
            if ((Get-Date) -gt $limite) { Log "p$q PASO EL LIMITE"; Stop-Process -Id $p.Id -Force -EA 0; break }
        }
        $fin = Ms-Remoto
        $con = [int]((Get-Process cargo, rustc -EA 0 | Measure-Object).Count -gt 0)
        $tps = ''
        if ((Get-Content $salida -Raw) -match '"tps_generacion":\s*([0-9.eE+-]+)') { $tps = $Matches[1] }
        $m = if ($cpus.Count) { ($cpus | Measure-Object -Average -Maximum) } else { $null }
        $cm = if ($m) { [string]::Format([Globalization.CultureInfo]::InvariantCulture, '{0:0.0}', $m.Average) } else { '' }
        $cx = if ($m) { [string]::Format([Globalization.CultureInfo]::InvariantCulture, '{0:0.0}', $m.Maximum) } else { '' }
        "$q,$ini,$fin,$tps,$cm,$cx,$($cpus.Count),$con" | Add-Content (Join-Path $D 'ventanas.csv')
        Log "p$q tps=$tps cpuPC media=$cm max=$cx cargo/rustc=$con"
    }
} finally {
    if ($ns) { Stop-Process -Id $ns.Id -Force -EA 0 }
    Start-Sleep 2
    # solo mi binario (dei-E3d) y mi muestreador por PID
    Log "remota: $(Remoto-Ps '$q = Get-Process dei-E3d -EA 0; if ($q) { $q | Stop-Process -Force }; Start-Sleep 2; (Get-Process dei-E3d -EA 0 | Measure-Object).Count')"
    if ($PidMuestreador) { Stop-Process -Id $PidMuestreador -Force -EA 0; Start-Sleep 5 }
    $f1 = ((Remoto-Ps "(Get-Content $CsvRemoto | Measure-Object -Line).Lines") -join '').Trim(); Start-Sleep 4
    $f2 = ((Remoto-Ps "(Get-Content $CsvRemoto | Measure-Object -Line).Lines") -join '').Trim()
    Log "muestreador tras matar su ssh: filas $f1 -> $f2 (iguales = ya no corre)"
    & scp.exe -q -i $Llave "dei@${Ip}:$($CsvRemoto.Replace('\','/'))" (Join-Path $D 'contadores-melina.csv')
    Log "fin; procesos dei en la PC: $((Get-Process dei* -EA 0 | Where-Object { $_.Name -ne 'dei-relay' } | Measure-Object).Count)"
    'FIN' | Set-Content (Join-Path $D 'FIN.txt')
}
