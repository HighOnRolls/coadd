# T1.26 (corre en la PC; lanzar con Start-Process). Config T1.4c: PC 0-17 (precarga, 4 hilos) + nodo MELINA 18-47 (--mmap).
# Cada corrida: nodo y `dei red servir` nuevos, un solo pedido de 128 tokens, nada en paralelo (sin muestreadores).
# Orden: 1 calentamiento de cache de disco (variante A, descartado) y luego reps x (A,B,C) intercalados.
param([ValidateSet('prueba','todo')][string]$Fase = 'todo', [int]$Reps = 3, [string]$Salida = 'D:\dev\dei\docs\reportes\T1.26-crudos\medicion', [int]$LimiteMin = 8)
$ErrorActionPreference = 'Stop'
$Dei = 'D:\dev\cargo-target\release\dei.exe'; $Ip = '192.168.1.166'
$Llave = 'C:\Users\Mateo\.ssh\dei_melina'; $R = 'C:\Users\dei\dei-nodo'
$SshA = @('-q', '-i', $Llave, '-o', 'BatchMode=yes')
$Utf8 = New-Object Text.UTF8Encoding($false)
$Vacio = 'D:\dev\tmp\vacio.txt'; [IO.File]::WriteAllText($Vacio, '')
$D = $Salida; New-Item -ItemType Directory -Force $D | Out-Null
$Sha = '6156304eb5a2c01d8c930646c68494f6694053b9115bdfbd2cfe27d8358ef014'
$Cuerpo = Join-Path $D 'pedido.json'
[IO.File]::WriteAllText($Cuerpo, '{"messages":[{"role":"user","content":"Write a very long story about a dragon and a train journey. Keep writing at least 600 words."}],"max_tokens":128,"temperature":0}', $Utf8)
function Log($t) { Add-Content (Join-Path $D 'sesion.log') ("{0} {1}" -f (Get-Date -Format 's'), $t) }
function Remoto([string]$cmd) { & ssh.exe @SshA "dei@$Ip" $cmd }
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
function Corrida([string]$nom, [int]$calentar) {
    $nerr = Join-Path $D "nodo-$nom.err"; Remove-Item $nerr -EA 0
    $ns = Start-Process ssh.exe -ArgumentList ($SshA + @("dei@$Ip", "cmd /c $R\dei.exe nodo --escuchar /ip4/0.0.0.0/tcp/47001 --clave $R\nodo.key --hilos 6 --mmap")) -RedirectStandardInput $Vacio -RedirectStandardOutput (Join-Path $D "nodo-$nom.out") -RedirectStandardError $nerr -PassThru -WindowStyle Hidden
    $srv = $null
    try {
        $dir = Espera-Escucha $nerr
        $plan = Join-Path $D 'plan.toml'
        [IO.File]::WriteAllText($plan, "modelo = 'D:/dev/modelos/Qwen3-30B-A3B-Q6_K.gguf'`n[primer_bloque]`nruta = 'D:/dev/modelos/bloques/qwen6-0-17-sc.gguf'`nhasta = 17`n[[nodos]]`nmultiaddr = '$dir'`nruta = 'C:/Users/dei/dei-nodo/qwen6-18-47.gguf'`ndesde = 18`nhasta = 47`nsha256 = '$Sha'`n", $Utf8)
        $t0 = Get-Date
        $srv = Start-Process $Dei -ArgumentList @('red','servir','--plan',$plan,'--escuchar','127.0.0.1:8080','--formato','f32','--hilos',4,'--clave','D:\dev\tmp\t123-coord.key','--calentar',$calentar) -RedirectStandardOutput (Join-Path $D "servir-$nom.out") -RedirectStandardError (Join-Path $D "servir-$nom.err") -NoNewWindow -PassThru
        $ok = $null; $estados = @{}
        while (((Get-Date) - $t0).TotalMinutes -lt $LimiteMin) {
            $c = (& curl.exe -s -m 5 -o NUL -w '%{http_code}' http://127.0.0.1:8080/health)
            $estados["$c"] = 1 + [int]$estados["$c"]
            if ($c -eq '200') { $ok = ((Get-Date) - $t0).TotalSeconds; break }
            if ($srv.HasExited) { throw "servir termino antes de dar OK" }
            Start-Sleep -Milliseconds 500
        }
        if ($null -eq $ok) { throw "servir no dio /health 200 en $LimiteMin min" }
        Log "$nom arranque hasta /health OK: $([math]::Round($ok,2)) s; codigos de /health vistos: $(($estados.GetEnumerator() | ForEach-Object { "$($_.Key)x$($_.Value)" }) -join ' ')"
        $t1 = Get-Date
        & curl.exe -s -m 600 -o (Join-Path $D "respuesta-$nom.json") -w '%{http_code}' -H 'Content-Type: application/json' --data-binary "@$Cuerpo" http://127.0.0.1:8080/v1/chat/completions | Set-Content (Join-Path $D "http-$nom.txt")
        $tot = ((Get-Date) - $t1).TotalSeconds
        Add-Content (Join-Path $D 'tiempos.csv') ([string]::Format([Globalization.CultureInfo]::InvariantCulture, "{0},{1},{2:F3},{3:F3}", $nom, $calentar, $ok, $tot))
        Log "$nom pedido listo en $([math]::Round($tot,1)) s"
    } finally {
        if ($srv) { Stop-Process -Id $srv.Id -Force -EA 0 }
        Stop-Process -Id $ns.Id -Force -EA 0; Start-Sleep 2
        Log "dei en MELINA tras matar nodo: $(Mata-Dei-Melina)"
    }
}
if (-not (Test-Path (Join-Path $D 'tiempos.csv'))) { 'corrida,calentar,arranque_s,pedido_total_s' | Set-Content (Join-Path $D 'tiempos.csv') }
Log "inicio fase $Fase; dei.exe PC $((Get-FileHash $Dei).Hash.Substring(0,12)); procesos dei en MELINA: $(Mata-Dei-Melina)"
try {
    if ($Fase -eq 'prueba') { Corrida 'prueba' 64 }
    else {
        Corrida 'descartada-A' 0
        foreach ($rep in 1..$Reps) { foreach ($v in @(@('A',0), @('B',64), @('C',256))) { Corrida "$($v[0])-$rep" $v[1] } }
    }
} finally {
    Log "fin; dei en MELINA: $(Mata-Dei-Melina)"
    'FIN' | Set-Content (Join-Path $D 'FIN.txt')
}
