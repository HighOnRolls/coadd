# T2.0m (Opus): especulacion con los adivinadores propios de Qwen3.6 (MTP y dflash, de ggml-org), EN MELINA sola.
# Variantes: base / draft-mtp / draft-dflash. 3 prompts x 200 tokens, temperatura 0. Crudos JSON completos con timings.
$ErrorActionPreference = 'Continue'
$R = 'C:\Users\dei\dei-nodo'; $Dir = "$R\t20m"; $S = "$R\srv\llama-server.exe"
$M = "$R\Qwen3.6-35B-A3B-Q4_K_M.gguf"
New-Item -ItemType Directory -Force $Dir | Out-Null
Add-Type -AssemblyName Microsoft.VisualBasic
function Ram { [math]::Round((New-Object Microsoft.VisualBasic.Devices.ComputerInfo).AvailablePhysicalMemory / 1GB, 2) }
'hora,variante,prompt,segundos,ram_libre_gb' | Set-Content "$Dir\marcas.csv"
$prompts = @(
  'Explica en espanol, en unos cinco parrafos, como funciona una red electrica domestica: tablero, disyuntor, diferencial y puesta a tierra.',
  'Write a Python function that parses a CSV file of sales (date, product, amount) and returns the total per month, with docstring and type hints.',
  'Resume la historia de la imprenta desde Gutenberg hasta hoy en una lista de diez puntos.'
)
$variantes = [ordered]@{
  'base'   = ''
  'mtp'    = "-md $R\mtp-Qwen3.6-35B-A3B-Q4_0.gguf --spec-type draft-mtp"
  'dflash' = "-md $R\dflash-Qwen3.6-35B-A3B-Q8_0.gguf --spec-type draft-dflash"
}
foreach ($v in $variantes.Keys) {
  $p = Start-Process $S -ArgumentList "-m $M -t 6 -c 4096 --host 127.0.0.1 --port 8090 -np 1 $($variantes[$v])" -PassThru -NoNewWindow -RedirectStandardError "$Dir\$v-server.err" -RedirectStandardOutput "$Dir\$v-server.out"
  $ok = $false
  for ($i = 0; $i -lt 200; $i++) { Start-Sleep 3; if ($p.HasExited) { break }; try { if ((Invoke-WebRequest http://127.0.0.1:8090/health -UseBasicParsing -TimeoutSec 2).StatusCode -eq 200) { $ok = $true; break } } catch {} }
  if (-not $ok) { "$((Get-Date).ToString('s')),$v,no arranco,," | Add-Content "$Dir\marcas.csv"; Stop-Process -Id $p.Id -Force -EA 0; continue }
  $b0 = @{ messages = @(@{ role = 'user'; content = 'Hola' }); max_tokens = 16; temperature = 0 } | ConvertTo-Json -Depth 5
  try { $null = Invoke-RestMethod http://127.0.0.1:8090/v1/chat/completions -Method Post -ContentType 'application/json; charset=utf-8' -Body ([Text.Encoding]::UTF8.GetBytes($b0)) -TimeoutSec 600 } catch {}
  for ($k = 0; $k -lt $prompts.Count; $k++) {
    $b = @{ messages = @(@{ role = 'user'; content = $prompts[$k] }); max_tokens = 200; temperature = 0; seed = 42; chat_template_kwargs = @{ enable_thinking = $false } } | ConvertTo-Json -Depth 5
    $t0 = Get-Date
    try {
      $r = Invoke-WebRequest http://127.0.0.1:8090/v1/chat/completions -Method Post -ContentType 'application/json; charset=utf-8' -Body ([Text.Encoding]::UTF8.GetBytes($b)) -UseBasicParsing -TimeoutSec 900
      [IO.File]::WriteAllText("$Dir\$v-p$k.json", $r.Content)
      "$((Get-Date).ToString('s')),$v,$k,$([math]::Round(((Get-Date)-$t0).TotalSeconds,1)),$(Ram)" | Add-Content "$Dir\marcas.csv"
    } catch { "$((Get-Date).ToString('s')),$v,$k,error $($_.Exception.Message)," | Add-Content "$Dir\marcas.csv" }
  }
  Stop-Process -Id $p.Id -Force; Start-Sleep 5
}
'FIN' | Set-Content "$Dir\FIN.txt"
