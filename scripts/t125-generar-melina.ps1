# T1.25 (corre EN MELINA): una sola corrida de `red generar` con MELINA de coordinador (mmap). Plan R3.
param([string]$Multi, [string]$Sha, [int]$Tokens = 513, [string]$Nombre, [string]$Fase = 'R3')
$ErrorActionPreference = 'Continue'
$R = 'C:\Users\dei\dei-nodo'; $Dir = "$R\t125\$Fase"
New-Item -ItemType Directory -Force $Dir | Out-Null
$plan = "$Dir\plan.toml"
$txt = "modelo = 'C:/Users/dei/dei-nodo/Qwen3-30B-A3B-Q6_K.gguf'`n[primer_bloque]`nruta = 'C:/Users/dei/dei-nodo/qwen6-0-43-sc.gguf'`nhasta = 43`n[[nodos]]`nmultiaddr = '$Multi'`nruta = 'D:/dev/modelos/bloques/qwen6-44-47.gguf'`ndesde = 44`nhasta = 47`nsha256 = '$Sha'`n"
[IO.File]::WriteAllText($plan, $txt, (New-Object Text.UTF8Encoding $false))
$t0 = Get-Date
cmd /c "`"$R\dei.exe`" red generar --plan `"$plan`" --prompt The --tokens $Tokens --formato f32 --hilos 6 --clave `"$R\coord.key`" --mmap > `"$Dir\$Nombre.out.txt`" 2> `"$Dir\$Nombre.out.txt.err`""
"$((Get-Date).ToString('s')) $Nombre codigo $LASTEXITCODE $([math]::Round(((Get-Date)-$t0).TotalSeconds,1)) s" | Add-Content "$Dir\marcas.txt"
