# T1.23 (corre en la PC; lanzar con Start-Process). Fases: prueba | caso1 | caso2.
# caso1: coordinador PC 0-17 (precarga, 4 hilos) + nodo MELINA 18-47 con --mmap, 513 tokens; el nodo se reinicia en cada corrida.
# caso2: coordinador MELINA 0-29-sc con --mmap (script de T1.20) + nodo PC 30-47 precargado, 257 tokens.
param([ValidateSet('prueba','caso1','caso2')][string]$Fase, [string]$Salida = 'D:\dev\dei\docs\reportes\T1.23-crudos')
$ErrorActionPreference = 'Stop'
$Dei = 'D:\dev\cargo-target\release\dei.exe'; $Ip = '192.168.1.166'; $IpPc = '192.168.1.85'
$Llave = 'C:\Users\Mateo\.ssh\dei_melina'; $R = 'C:\Users\dei\dei-nodo'
$SshA = @('-q', '-i', $Llave, '-o', 'BatchMode=yes')
$Utf8 = New-Object Text.UTF8Encoding($false)
$Vacio = 'D:\dev\tmp\vacio.txt'; [IO.File]::WriteAllText($Vacio, '')
$D = Join-Path $Salida $Fase; New-Item -ItemType Directory -Force $D | Out-Null
function Log($t) { Add-Content (Join-Path $D 'sesion.log') ("{0} {1}" -f (Get-Date -Format 's'), $t) }
function Remoto([string]$cmd) { & ssh.exe @SshA "dei@$Ip" $cmd }
# Carga de CPU de la PC (CIM, no depende del idioma): total y los 3 procesos que mas usan, 3 muestras de 1 s.
function Carga-Pc($etiqueta) {
    $tot = @(); $top = @{}
    1..3 | ForEach-Object {
        $tot += (Get-CimInstance Win32_PerfFormattedData_PerfOS_Processor -Filter "Name='_Total'").PercentProcessorTime
        Get-CimInstance Win32_PerfFormattedData_PerfProc_Process | Where-Object { $_.Name -notin '_Total','Idle' } |
            ForEach-Object { $top[$_.Name] = [double]$top[$_.Name] + $_.PercentProcessorTime }
        Start-Sleep -Seconds 1
    }
    $t = ($top.GetEnumerator() | Sort-Object Value -Descending | Select-Object -First 3 | ForEach-Object { "{0}={1:N0}" -f $_.Key, ($_.Value / 3) }) -join ';'
    $ram = [math]::Round((Get-CimInstance Win32_OperatingSystem).FreePhysicalMemory / 1MB, 2)
    $inv = [Globalization.CultureInfo]::InvariantCulture
    $l = [string]::Format($inv, "{0},{1},{2:F1},{3:F2},{4}", (Get-Date -Format 's'), $etiqueta, (($tot | Measure-Object -Average).Average), $ram, $t)
    if (-not (Test-Path (Join-Path $D 'cpu-pc.csv'))) { 'hora,etiqueta,cpu_total_pct,ram_libre_gb,top3_pct' | Set-Content (Join-Path $D 'cpu-pc.csv') }
    Add-Content (Join-Path $D 'cpu-pc.csv') $l; Log "carga PC $l"
}
function Inicia-Muestreo {
    & scp.exe @SshA (Join-Path $PSScriptRoot 't123-ram-melina.ps1') "dei@${Ip}:C:/Users/dei/dei-nodo/t123-ram-melina.ps1"
    Remoto "New-Item -ItemType Directory -Force $R\t123\$Fase | Out-Null; Remove-Item $R\t123\$Fase\parar -EA 0"
    $script:mu = Start-Process ssh.exe -ArgumentList ($SshA + @("dei@$Ip", "powershell -NoProfile -ExecutionPolicy Bypass -File $R\t123-ram-melina.ps1 -Dir $R\t123\$Fase")) -RedirectStandardInput $Vacio -RedirectStandardOutput (Join-Path $D 'ssh-muestreo.out') -RedirectStandardError (Join-Path $D 'ssh-muestreo.err') -PassThru -WindowStyle Hidden
}
function Para-Muestreo {
    Remoto "New-Item $R\t123\$Fase\parar -ItemType File -Force | Out-Null"
    Start-Sleep 4
    & scp.exe @SshA "dei@${Ip}:C:/Users/dei/dei-nodo/t123/$Fase/ram.csv" (Join-Path $D 'ram-melina.csv')
    Stop-Process -Id $script:mu.Id -Force -EA 0
}
# taskkill da "Acceso denegado" por SSH y matar el ssh local no mata al nodo (cmd /c): se usa Stop-Process en MELINA.
function Mata-Dei-Melina {
    $c = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes('Get-Process dei -EA 0 | Stop-Process -Force; Start-Sleep 2; (Get-Process dei -EA 0 | Measure-Object).Count'))
    Remoto "powershell -NoProfile -EncodedCommand $c"
}
function Espera-Escucha($errf) {
    foreach ($i in 1..120) {
        if (Test-Path $errf) { $l = Get-Content $errf | Where-Object { $_ -like 'escuchando en *' } | Select-Object -First 1; if ($l) { return $l.Substring(14).Trim() } }
        Start-Sleep 1
    }
    throw "el nodo no dijo donde escucha ($errf)"
}
$hashMel = (Remoto "(Get-FileHash $R\dei.exe).Hash").Trim().Substring(0,12)
Log "inicio fase $Fase; dei.exe PC $((Get-FileHash $Dei).Hash.Substring(0,12)); MELINA $hashMel; procesos dei en MELINA: $(Mata-Dei-Melina)"
try {
    Inicia-Muestreo
    if ($Fase -eq 'prueba') { Start-Sleep 10; Carga-Pc 'prueba' }
    elseif ($Fase -eq 'caso1') {
        $sha = '6156304eb5a2c01d8c930646c68494f6694053b9115bdfbd2cfe27d8358ef014'
        foreach ($n in 0..3) {
            $nom = if ($n -eq 0) { 'calentamiento' } else { "rep-$n" }
            Carga-Pc "antes-$nom"
            $nerr = Join-Path $D "nodo-$nom.err"; Remove-Item $nerr -EA 0
            $ns = Start-Process ssh.exe -ArgumentList ($SshA + @("dei@$Ip", "cmd /c $R\dei.exe nodo --escuchar /ip4/0.0.0.0/tcp/47001 --clave $R\nodo.key --hilos 6 --mmap")) -RedirectStandardInput $Vacio -RedirectStandardOutput (Join-Path $D "nodo-$nom.out") -RedirectStandardError $nerr -PassThru -WindowStyle Hidden
            $dir = Espera-Escucha $nerr
            $plan = Join-Path $D 'plan.toml'
            [IO.File]::WriteAllText($plan, "modelo = 'D:/dev/modelos/Qwen3-30B-A3B-Q6_K.gguf'`n[primer_bloque]`nruta = 'D:/dev/modelos/bloques/qwen6-0-17-sc.gguf'`nhasta = 17`n[[nodos]]`nmultiaddr = '$dir'`nruta = 'C:/Users/dei/dei-nodo/qwen6-18-47.gguf'`ndesde = 18`nhasta = 47`nsha256 = '$sha'`n", $Utf8)
            $t0 = Get-Date
            $p = Start-Process $Dei -ArgumentList @('red','generar','--plan',$plan,'--prompt','The','--tokens',513,'--formato','f32','--hilos',4,'--clave','D:\dev\tmp\t123-coord.key') -RedirectStandardOutput (Join-Path $D "$nom.out.txt") -RedirectStandardError (Join-Path $D "$nom.out.txt.err") -Wait -NoNewWindow -PassThru
            Log "$nom codigo $($p.ExitCode) $([math]::Round(((Get-Date)-$t0).TotalSeconds,1)) s"
            Carga-Pc "despues-$nom"
            Stop-Process -Id $ns.Id -Force -EA 0; Start-Sleep 2; Log "dei en MELINA tras matar nodo: $(Mata-Dei-Melina)"
        }
    }
    else {
        $nerr = Join-Path $D 'nodo-pc.err'; Remove-Item $nerr -EA 0
        $np = Start-Process $Dei -ArgumentList @('nodo','--escuchar','/ip4/0.0.0.0/tcp/4001','--clave','D:\dev\tmp\t123-pc.key','--hilos',6) -RedirectStandardOutput (Join-Path $D 'nodo-pc.out') -RedirectStandardError $nerr -PassThru -WindowStyle Hidden
        try {
            $dir = Espera-Escucha $nerr
            $multi = $dir -replace '/ip4/[0-9.]+/', "/ip4/$IpPc/"
            Carga-Pc 'antes-caso2'
            & scp.exe @SshA 'D:\dev\dei\docs\reportes\T1.20-crudos\t120-melina.ps1' "dei@${Ip}:C:/Users/dei/dei-nodo/t123-generar.ps1"
            # El script de T1.20 trae su propio muestreador (ram.csv en t123c2); el nuestro corre aparte en t123\caso2.
            Remoto "powershell -NoProfile -ExecutionPolicy Bypass -File $R\t123-generar.ps1 -Multi '$multi' -Sha 896e8fc2205a4493231fd698105ad292a74a251dda267b74beb283ce8a489365 -Reps 3 -Tokens 257 -Sub t123c2" | Set-Content (Join-Path $D 'ssh-generar.out')
            Carga-Pc 'despues-caso2'
            foreach ($f in 'marcas.txt','ram.csv','plan.toml','calentamiento.out.txt','calentamiento.out.txt.err','rep-1.out.txt','rep-1.out.txt.err','rep-2.out.txt','rep-2.out.txt.err','rep-3.out.txt','rep-3.out.txt.err') {
                & scp.exe @SshA "dei@${Ip}:C:/Users/dei/dei-nodo/t123c2/$f" (Join-Path $D $f)
            }
        } finally { Stop-Process -Id $np.Id -Force -EA 0 }
    }
} finally {
    Para-Muestreo
    Log "fin; dei en MELINA: $(Mata-Dei-Melina)"
    'FIN' | Set-Content (Join-Path $D 'FIN.txt')
}
