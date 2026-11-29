# T2.0s (Opus): sondeo de especulacion, corre EN MELINA. Sin codigo de DEI: llama-server con borrador.
# Variantes: base (sin especulacion), borrador Qwen3-0.6B n-max 3 y 6, n-gram simple. 3 prompts x 200 tokens, temperatura 0.
# Guarda la respuesta JSON completa de cada pedido (incluye timings: draft_n, draft_n_accepted si los da el servidor).
$ErrorActionPreference = 'Stop'
$R = 'C:\Users\dei\dei-nodo'; $Dir = "$R\t20s"; $S = "$R\srv\llama-server.exe"
$M = "$R\Qwen3-30B-A3B-Q4_K_M.gguf"; $D = "$R\Qwen3-0.6B-Q8_0.gguf"
New-Item -ItemType Directory -Force $Dir | Out-Null
Add-Type -AssemblyName Microsoft.VisualBasic
function Ram { [math]::Round((New-Object Microsoft.VisualBasic.Devices.ComputerInfo).AvailablePhysicalMemory / 1GB, 2) }
"RAM libre inicial GB: $(Ram)" | Set-Content "$Dir\ram-inicial.txt"
$prompts = @(
  'Explica en espanol, en unos cinco parrafos, como funciona una red electrica domestica: tablero, disyuntor, diferencial y puesta a tierra.',
  'Write a Python function that parses a CSV file of sales (date, product, amount) and returns the total per month, with docstring and type hints.',
  'Resume la historia de la imprenta desde Gutenberg hasta hoy en una lista de diez puntos.'
)
$variantes = [ordered]@{
  'base'      = ''
  'borr3'     = "-md $D --spec-type draft-simple --spec-draft-n-max 3 -td 6"
  'borr6'     = "-md $D --spec-type draft-simple --spec-draft-n-max 6 -td 6"
  'ngram'     = '--spec-type ngram-simple'
}
'hora,variante,prompt,segundos,ram_libre_gb' | Set-Content "$Dir\marcas.csv"
foreach ($v in $variantes.Keys) {
  if ((Get-Date).Hour -ge 7 -and (Get-Date).Hour -lt 22) { "$v salteada por hora" | Add-Content "$Dir\marcas.csv"; continue }
  $args2 = "-m $M -t 6 -c 4096 --host 127.0.0.1 --port 8090 -np 1 $($variantes[$v])"
  $p = Start-Process $S -ArgumentList $args2 -PassThru -NoNewWindow -RedirectStandardError "$Dir\$v-server.err" -RedirectStandardOutput "$Dir\$v-server.out"
  $ok = $false
  for ($i = 0; $i -lt 200; $i++) { Start-Sleep 3; try { if ((Invoke-WebRequest http://127.0.0.1:8090/health -UseBasicParsing -TimeoutSec 2).StatusCode -eq 200) { $ok = $true; break } } catch {} }
  if (-not $ok) { "$v no arranco" | Add-Content "$Dir\marcas.csv"; Stop-Process -Id $p.Id -Force -EA 0; continue }
  # calentamiento (no se registra)
  $b0 = @{ messages = @(@{ role = 'user'; content = 'Hola /no_think' }); max_tokens = 16; temperature = 0 } | ConvertTo-Json -Depth 5
  $null = Invoke-RestMethod http://127.0.0.1:8090/v1/chat/completions -Method Post -ContentType 'application/json; charset=utf-8' -Body ([Text.Encoding]::UTF8.GetBytes($b0))
  for ($k = 0; $k -lt $prompts.Count; $k++) {
    $b = @{ messages = @(@{ role = 'user'; content = $prompts[$k] + ' /no_think' }); max_tokens = 200; temperature = 0; seed = 42 } | ConvertTo-Json -Depth 5
    $t0 = Get-Date
    $r = Invoke-WebRequest http://127.0.0.1:8090/v1/chat/completions -Method Post -ContentType 'application/json; charset=utf-8' -Body ([Text.Encoding]::UTF8.GetBytes($b)) -UseBasicParsing -TimeoutSec 900
    [IO.File]::WriteAllText("$Dir\$v-p$k.json", $r.Content)
    "$((Get-Date).ToString('s')),$v,$k,$([math]::Round(((Get-Date)-$t0).TotalSeconds,1)),$(Ram)" | Add-Content "$Dir\marcas.csv"
  }
  Stop-Process -Id $p.Id -Force; Start-Sleep 5
}
'FIN' | Set-Content "$Dir\FIN.txt"
