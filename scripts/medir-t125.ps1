# T1.25 (corre en la PC; lanzar con Start-Process). Reparto: R1 | R2 | R3 | prueba. Cada corrida es un proceso nuevo y el nodo se reinicia.
# R1: PC 0-15 (precarga, 4 hilos) + nodo MELINA 16-47 (--mmap).  R2: PC 0-9 + nodo MELINA 10-47.
# R3: coordinador MELINA 0-43-sc (--mmap, 6 hilos) + nodo PC 44-47 (6 hilos).
param([ValidateSet('prueba','R1','R2','R3')][string]$Fase, [int]$Reps = 3, [string]$Salida = 'D:\dev\dei\docs\reportes\T1.25-crudos', [int]$LimiteMin = 25)
$ErrorActionPreference = 'Stop'
$Dei = 'D:\dev\cargo-target\release\dei.exe'; $Ip = '192.168.1.166'; $IpPc = '192.168.1.85'
$Llave = 'C:\Users\Mateo\.ssh\dei_melina'; $R = 'C:\Users\dei\dei-nodo'
$SshA = @('-q', '-i', $Llave, '-o', 'BatchMode=yes')
$Utf8 = New-Object Text.UTF8Encoding($false)
$Vacio = 'D:\dev\tmp\vacio.txt'; [IO.File]::WriteAllText($Vacio, '')
$D = Join-Path $Salida $Fase; New-Item -ItemType Directory -Force $D | Out-Null
$Bl = 'D:/dev/modelos/bloques'
$shaMel = @{ R1 = '75aebb36013e51de778638b71855876f5f5f94ad7889e08aba0f9ea0ef0509b5'; R2 = '6ee580052b536e35ee93c47c2a8bc8960d022382d7e96452e42202e23be5b98f' }
$shaPc44 = '5c15354dd2d5dbdde5707d3b8c490d538a7e3da549b29534dffb336a4f498bb0'
function Log($t) { Add-Content (Join-Path $D 'sesion.log') ("{0} {1}" -f (Get-Date -Format 's'), $t) }
function Remoto([string]$cmd) { & ssh.exe @SshA "dei@$Ip" $cmd }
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
    Remoto "New-Item -ItemType Directory -Force $R\t125\$Fase | Out-Null; Remove-Item $R\t125\$Fase\parar -EA 0"
    $script:mu = Start-Process ssh.exe -ArgumentList ($SshA + @("dei@$Ip", "powershell -NoProfile -ExecutionPolicy Bypass -File $R\t123-ram-melina.ps1 -Dir $R\t125\$Fase")) -RedirectStandardInput $Vacio -RedirectStandardOutput (Join-Path $D 'ssh-muestreo.out') -RedirectStandardError (Join-Path $D 'ssh-muestreo.err') -PassThru -WindowStyle Hidden
}
function Para-Muestreo {
    Remoto "New-Item $R\t125\$Fase\parar -ItemType File -Force | Out-Null"
    Start-Sleep 4
    & scp.exe @SshA "dei@${Ip}:C:/Users/dei/dei-nodo/t125/$Fase/ram.csv" (Join-Path $D 'ram-melina.csv')
    Stop-Process -Id $script:mu.Id -Force -EA 0
}
# taskkill da "Acceso denegado" por SSH: se usa Stop-Process en MELINA via -EncodedCommand.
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
# Espera con limite; si se pasa, mata y corta la sesion.
function Espera-Proceso($p, $nom) {
    if (-not $p.WaitForExit($LimiteMin * 60000)) { Log "$nom PASO EL LIMITE de $LimiteMin min, se mata"; Stop-Process -Id $p.Id -Force -EA 0; throw "$nom paso el limite" }
}
$hashMel = (Remoto "(Get-FileHash $R\dei.exe).Hash").Trim().Substring(0,12)
Log "inicio fase $Fase; dei.exe PC $((Get-FileHash $Dei).Hash.Substring(0,12)); MELINA $hashMel; procesos dei en MELINA: $(Mata-Dei-Melina)"
try {
    Inicia-Muestreo
    if ($Fase -eq 'prueba') { Start-Sleep 10; Carga-Pc 'prueba' }
    elseif ($Fase -in 'R1','R2') {
        $cd = if ($Fase -eq 'R1') { 15 } else { 9 }; $nd = $cd + 1
        foreach ($n in 0..$Reps) {
            $nom = if ($n -eq 0) { 'calentamiento' } else { "rep-$n" }
            Carga-Pc "antes-$nom"
            $nerr = Join-Path $D "nodo-$nom.err"; Remove-Item $nerr -EA 0
            $ns = Start-Process ssh.exe -ArgumentList ($SshA + @("dei@$Ip", "cmd /c $R\dei.exe nodo --escuchar /ip4/0.0.0.0/tcp/47001 --clave $R\nodo.key --hilos 6 --mmap")) -RedirectStandardInput $Vacio -RedirectStandardOutput (Join-Path $D "nodo-$nom.out") -RedirectStandardError $nerr -PassThru -WindowStyle Hidden
            $dir = Espera-Escucha $nerr
            $plan = Join-Path $D 'plan.toml'
            [IO.File]::WriteAllText($plan, "modelo = 'D:/dev/modelos/Qwen3-30B-A3B-Q6_K.gguf'`n[primer_bloque]`nruta = '$Bl/qwen6-0-$cd-sc.gguf'`nhasta = $cd`n[[nodos]]`nmultiaddr = '$dir'`nruta = 'C:/Users/dei/dei-nodo/qwen6-$nd-47.gguf'`ndesde = $nd`nhasta = 47`nsha256 = '$($shaMel[$Fase])'`n", $Utf8)
            $t0 = Get-Date
            $p = Start-Process $Dei -ArgumentList @('red','generar','--plan',$plan,'--prompt','The','--tokens',513,'--formato','f32','--hilos',4,'--clave','D:\dev\tmp\t123-coord.key') -RedirectStandardOutput (Join-Path $D "$nom.out.txt") -RedirectStandardError (Join-Path $D "$nom.out.txt.err") -NoNewWindow -PassThru
            Espera-Proceso $p $nom
            Log "$nom codigo $($p.ExitCode) $([math]::Round(((Get-Date)-$t0).TotalSeconds,1)) s"
            Carga-Pc "despues-$nom"
            Stop-Process -Id $ns.Id -Force -EA 0; Start-Sleep 2; Log "dei en MELINA tras matar nodo: $(Mata-Dei-Melina)"
        }
    }
    else {
        & scp.exe @SshA (Join-Path $PSScriptRoot 't125-generar-melina.ps1') "dei@${Ip}:C:/Users/dei/dei-nodo/t125-generar-melina.ps1"
        foreach ($n in 0..$Reps) {
            $nom = if ($n -eq 0) { 'calentamiento' } else { "rep-$n" }
            Carga-Pc "antes-$nom"
            $nerr = Join-Path $D "nodo-pc-$nom.err"; Remove-Item $nerr -EA 0
            $np = Start-Process $Dei -ArgumentList @('nodo','--escuchar','/ip4/0.0.0.0/tcp/4001','--clave','D:\dev\tmp\t123-pc.key','--hilos',6) -RedirectStandardOutput (Join-Path $D "nodo-pc-$nom.out") -RedirectStandardError $nerr -PassThru -WindowStyle Hidden
            try {
                $dir = Espera-Escucha $nerr
                $multi = $dir -replace '/ip4/[0-9.]+/', "/ip4/$IpPc/"
                $t0 = Get-Date
                $p = Start-Process ssh.exe -ArgumentList ($SshA + @("dei@$Ip", "powershell -NoProfile -ExecutionPolicy Bypass -File $R\t125-generar-melina.ps1 -Multi '$multi' -Sha $shaPc44 -Tokens 513 -Nombre $nom -Fase R3")) -RedirectStandardInput $Vacio -RedirectStandardOutput (Join-Path $D "ssh-generar-$nom.out") -RedirectStandardError (Join-Path $D "ssh-generar-$nom.err") -PassThru -WindowStyle Hidden
                Espera-Proceso $p $nom
                Log "$nom ssh codigo $($p.ExitCode) $([math]::Round(((Get-Date)-$t0).TotalSeconds,1)) s"
                foreach ($f in "$nom.out.txt","$nom.out.txt.err") { & scp.exe @SshA "dei@${Ip}:C:/Users/dei/dei-nodo/t125/R3/$f" (Join-Path $D $f) }
            } finally { Stop-Process -Id $np.Id -Force -EA 0; Start-Sleep 2 }
            Carga-Pc "despues-$nom"
            Log "dei en MELINA tras la corrida: $(Mata-Dei-Melina)"
        }
        & scp.exe @SshA "dei@${Ip}:C:/Users/dei/dei-nodo/t125/R3/marcas.txt" (Join-Path $D 'marcas.txt')
    }
} finally {
    Para-Muestreo
    Log "fin; dei en MELINA: $(Mata-Dei-Melina)"
    'FIN' | Set-Content (Join-Path $D 'FIN.txt')
}
