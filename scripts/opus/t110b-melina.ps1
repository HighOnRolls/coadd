# T1.10s (Opus): corre EN MELINA (coordinador, capas 0-29 con mmap). Nodo = principal (30-47).
# Modo 'internet': por el hotspot del Xiaomi hacia la IP publica de casa con el puerto 4001 abierto. Modo 'cable': por el cable directo.
param([string]$Modo, [string]$Multi, [string]$Sha)
$ErrorActionPreference = 'Continue'
$R = 'C:\Users\dei\dei-nodo'; $Dir = "$R\t110\$Modo-b"
New-Item -ItemType Directory -Force $Dir | Out-Null
$plan = "$Dir\plan.toml"
$txt = "modelo = 'C:/Users/dei/dei-nodo/Qwen3-30B-A3B-Q6_K.gguf'`n[primer_bloque]`nruta = 'C:/Users/dei/dei-nodo/qwen6-0-29-sc.gguf'`nhasta = 29`n[[nodos]]`nmultiaddr = '$Multi'`nruta = 'D:/dev/modelos/bloques/qwen6-30-47.gguf'`ndesde = 30`nhasta = 47`nsha256 = '$Sha'`n"
[IO.File]::WriteAllText($plan, $txt, (New-Object Text.UTF8Encoding $false))
function Generar($archivo) {
  $t0 = Get-Date
  $p = $null; foreach ($intento in 1..4) { try { $p = Start-Process "$R\dei.exe" -ArgumentList @('red','generar','--plan',$plan,'--prompt','"The"','--tokens','129','--formato','f32','--hilos','6','--clave',"$R\coord.key",'--mmap') -PassThru -NoNewWindow -RedirectStandardOutput "$Dir\$archivo" -RedirectStandardError "$Dir\$archivo.err" -ErrorAction Stop; break } catch { Start-Sleep 10 } }
  if (-not $p) { "$archivo no arranco" | Add-Content "$Dir\marcas.txt"; return }
  $null = $p.Handle
  if (-not $p.WaitForExit(900000)) { $p.Kill(); "$archivo cortado" | Add-Content "$Dir\marcas.txt"; return }
  "$((Get-Date).ToString('s')) $archivo codigo $($p.ExitCode) $([math]::Round(((Get-Date)-$t0).TotalSeconds,1)) s" | Add-Content "$Dir\marcas.txt"
}
Generar 'calentamiento.out.txt'
foreach ($r in 1, 2, 3) { Generar "rep-$r.out.txt" }
'FIN' | Set-Content "$Dir\FIN.txt"
