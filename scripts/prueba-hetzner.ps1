$ErrorActionPreference = 'Continue'
$env:TEMP = 'D:\dev\tmp'
$D = 'D:\dev\cargo-target-par\debug\dei.exe'
$B = 'D:\dev\tmp\r3\hz'
$MODELO = 'D:\dev\modelos\Qwen3-0.6B-Q8_0.gguf'
if (Test-Path $B) { Remove-Item -Recurse -Force $B }
New-Item -ItemType Directory -Force "$B\anfitrion\redes\prueba", "$B\miembro", "$B\app" | Out-Null
$L = "$B\resumen.log"
"$(Get-Date -f s) inicio (sin equipo.json)" | Set-Content $L
$desde = (Get-Date).ToUniversalTime().ToString('yyyy-MM-dd HH:mm:ss')
$url = 'https://huggingface.co/Qwen/Qwen3-0.6B-GGUF/resolve/main/Qwen3-0.6B-Q8_0.gguf'
$a = Start-Process $D -ArgumentList 'red', 'crear', '--modelo', $MODELO, '--url-modelo', $url, '--nombre', 'prueba', '--carpeta', "$B\anfitrion", '--nodos', '1', '--puerto-api', '8166', '--puerto-directo', '4187' -RedirectStandardError "$B\anfitrion.err" -RedirectStandardOutput "$B\anfitrion.out" -PassThru -WindowStyle Hidden
"anfitrion PID $($a.Id)" | Add-Content $L
$codigo = $null
for ($i = 0; $i -lt 60 -and -not $codigo; $i++) { Start-Sleep 2; $m = Select-String -Path "$B\anfitrion.err", "$B\anfitrion.out" -Pattern '(dei1[0-9A-Za-z._-]{40,})' -ErrorAction SilentlyContinue | Select-Object -First 1; if ($m) { $codigo = $m.Matches[0].Groups[1].Value } }
if (-not $codigo) { 'SIN_INVITACION' | Add-Content $L; Stop-Process -Id $a.Id; exit 1 }
$u = Start-Process $D -ArgumentList 'unirme', $codigo, '--carpeta', "$B\miembro" -RedirectStandardError "$B\miembro.err" -RedirectStandardOutput "$B\miembro.out" -PassThru -WindowStyle Hidden
"miembro PID $($u.Id)" | Add-Content $L
# La app del miembro: carpeta vacia y despues se le copian la invitacion y la clave.
$env:DEI_RECEPCIONISTA_RUTA = $MODELO
$env:DEI_CONVERSACIONES = "$B\app\conversaciones"
$p = Start-Process $D -ArgumentList 'app', '--puerto', '8167', '--carpeta', "$B\app", '--sin-navegador' -RedirectStandardError "$B\app.err" -RedirectStandardOutput "$B\app.out" -PassThru -WindowStyle Hidden
"app PID $($p.Id)" | Add-Content $L
for ($i = 0; $i -lt 40 -and -not (Test-Path "$B\miembro\red.psk"); $i++) { Start-Sleep 1 }
Start-Sleep 3
Copy-Item "$B\miembro\invitacion.json", "$B\miembro\red.psk" "$B\app\" -Force
$reserva = $false
for ($i = 0; $i -lt 40 -and -not $reserva; $i++) { Start-Sleep 2; $reserva = [bool](Select-String -Path "$B\miembro.err", "$B\miembro.out" -Pattern 'me dejo de reserva' -ErrorAction SilentlyContinue) }
"miembro de reserva: $reserva" | Add-Content $L
$body = '{"model":"x","messages":[{"role":"user","content":"Nombra la capital de Francia en una palabra."}],"max_tokens":24,"temperature":0,"chat_template_kwargs":{"enable_thinking":false}}'
function Pedir($puerto) { try { (Invoke-RestMethod -Uri "http://127.0.0.1:$puerto/v1/chat/completions" -Method Post -Body $body -ContentType 'application/json' -TimeoutSec 90).choices[0].message.content } catch { "ERROR: $_" } }
$ok = $false
for ($i = 0; $i -lt 30 -and -not $ok; $i++) {
    Start-Sleep 4
    $r = Pedir 8167
    if ($r -and $r -notlike 'ERROR*') { "$(Get-Date -f T) MIEMBRO1: $r" | Add-Content $L; $ok = $true } else { $ultimo = $r }
}
if (-not $ok) { "MIEMBRO1 SIN RESPUESTA: $ultimo" | Add-Content $L }
"$(Get-Date -f T) ANFITRION1: $(Pedir 8166)" | Add-Content $L
Start-Sleep 75
"$(Get-Date -f T) MIEMBRO2 (+75s): $(Pedir 8167)" | Add-Content $L
"host HasExited=$($a.HasExited) miembro HasExited=$($u.HasExited) app HasExited=$($p.HasExited)" | Add-Content $L
$j = & ssh -n -i D:\dev\dei-resultados\claves\hetzner-coadd root@2.29.186.152 "journalctl -u coadd-relay --since '$desde' --no-pager -o cat" 2>$null
"journal Hetzner desde $desde UTC: $(@($j).Count) lineas, NoReservation=$(@($j | Select-String 'NoReservation').Count)" | Add-Content $L
$j | Set-Content "$B\journal-hetzner.txt"
Stop-Process -Id $p.Id -ErrorAction SilentlyContinue
Stop-Process -Id $u.Id -ErrorAction SilentlyContinue
Stop-Process -Id $a.Id -ErrorAction SilentlyContinue
"$(Get-Date -f s) FIN" | Add-Content $L
