# T1.20 (Opus, Code sin sesion): corre EN MELINA. Igual que t110d (coordinador 0-29-sc con mmap, nodo = principal 30-47)
# pero por Wi-Fi y con muestreo de RAM libre y working set de dei.exe cada 1 s (cada muestra se escribe al momento).
param([string]$Multi, [string]$Sha, [int]$Reps = 3, [int]$Tokens = 129, [string]$Sub = "t120")
$ErrorActionPreference = 'Continue'
$R = 'C:\Users\dei\dei-nodo'; $Dir = "$R\$Sub"
New-Item -ItemType Directory -Force $Dir | Out-Null
$plan = "$Dir\plan.toml"
$txt = "modelo = 'C:/Users/dei/dei-nodo/Qwen3-30B-A3B-Q6_K.gguf'`n[primer_bloque]`nruta = 'C:/Users/dei/dei-nodo/qwen6-0-29-sc.gguf'`nhasta = 29`n[[nodos]]`nmultiaddr = '$Multi'`nruta = 'D:/dev/modelos/bloques/qwen6-30-47.gguf'`ndesde = 30`nhasta = 47`nsha256 = '$Sha'`n"
[IO.File]::WriteAllText($plan, $txt, (New-Object Text.UTF8Encoding $false))
Remove-Item "$Dir\parar" -EA 0
$muestreo = Start-Job -ArgumentList $Dir -ScriptBlock {
  param($Dir)
  Add-Type -AssemblyName Microsoft.VisualBasic
  $ci = New-Object Microsoft.VisualBasic.Devices.ComputerInfo
  'hora,ram_libre_gb,dei_ws_gb,dei_privada_gb' | Set-Content "$Dir\ram.csv"
  while (-not (Test-Path "$Dir\parar")) {
    $p = Get-Process dei -EA 0 | Select-Object -First 1
    $ws = if ($p) { [math]::Round($p.WorkingSet64 / 1GB, 3) } else { '' }
    $pv = if ($p) { [math]::Round($p.PrivateMemorySize64 / 1GB, 3) } else { '' }
    "$((Get-Date).ToString('HH:mm:ss.fff')),$([math]::Round($ci.AvailablePhysicalMemory / 1GB, 3)),$ws,$pv" | Add-Content "$Dir\ram.csv"
    Start-Sleep -Milliseconds 1000
  }
}
function Generar($archivo) {
  $t0 = Get-Date
  cmd /c "`"$R\dei.exe`" red generar --plan `"$plan`" --prompt The --tokens $Tokens --formato f32 --hilos 6 --clave `"$R\coord.key`" --mmap > `"$Dir\$archivo`" 2> `"$Dir\$archivo.err`""
  "$((Get-Date).ToString('s')) $archivo codigo $LASTEXITCODE $([math]::Round(((Get-Date)-$t0).TotalSeconds,1)) s" | Add-Content "$Dir\marcas.txt"
}
if ($Reps -eq 0) { Start-Sleep 10 } else {
  Generar 'calentamiento.out.txt'
  foreach ($n in 1..$Reps) { Generar "rep-$n.out.txt" }
}
New-Item "$Dir\parar" -ItemType File -Force | Out-Null
Wait-Job $muestreo -Timeout 10 | Out-Null; Remove-Job $muestreo -Force
'FIN' | Set-Content "$Dir\FIN.txt"
