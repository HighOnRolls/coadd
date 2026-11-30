# T1.10s-c (Opus): corre EN MELINA (coordinador, capas 0-29 con mmap). Nodo = principal (30-47).
# Llama a dei.exe con cmd /c (Start-Process fallaba en la segunda llamada de la misma sesion SSH).
param([string]$Modo, [string]$Multi, [string]$Sha)
$ErrorActionPreference = 'Continue'
$R = 'C:\Users\dei\dei-nodo'; $Dir = "$R\t110\$Modo-d"
New-Item -ItemType Directory -Force $Dir | Out-Null
$plan = "$Dir\plan.toml"
$txt = "modelo = 'C:/Users/dei/dei-nodo/Qwen3-30B-A3B-Q6_K.gguf'`n[primer_bloque]`nruta = 'C:/Users/dei/dei-nodo/qwen6-0-29-sc.gguf'`nhasta = 29`n[[nodos]]`nmultiaddr = '$Multi'`nruta = 'D:/dev/modelos/bloques/qwen6-30-47.gguf'`ndesde = 30`nhasta = 47`nsha256 = '$Sha'`n"
[IO.File]::WriteAllText($plan, $txt, (New-Object Text.UTF8Encoding $false))
function Generar($archivo) {
  $t0 = Get-Date
  cmd /c "`"$R\dei.exe`" red generar --plan `"$plan`" --prompt The --tokens 129 --formato f32 --hilos 6 --clave `"$R\coord.key`" --mmap > `"$Dir\$archivo`" 2> `"$Dir\$archivo.err`""
  "$((Get-Date).ToString('s')) $archivo codigo $LASTEXITCODE $([math]::Round(((Get-Date)-$t0).TotalSeconds,1)) s" | Add-Content "$Dir\marcas.txt"
}
Generar 'calentamiento.out.txt'
foreach ($n in 1, 2, 3) { Generar "rep-$n.out.txt" }
'FIN' | Set-Content "$Dir\FIN.txt"
