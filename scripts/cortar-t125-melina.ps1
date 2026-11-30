# T1.25: corre EN MELINA. Corta los 3 bloques de MELINA desde su Q6 y anota sha256.
$ErrorActionPreference = 'Stop'
$R = 'C:\Users\dei\dei-nodo'; $Q = "$R\Qwen3-30B-A3B-Q6_K.gguf"
$out = "$R\t125-bloques.txt"; Remove-Item $out -EA 0
foreach ($b in @(@(16,47,''), @(10,47,''), @(0,43,'-sc'))) {
  $f = "$R\qwen6-$($b[0])-$($b[1])$($b[2]).gguf"
  $sc = @(); if ($b[2]) { $sc = @('--sin-cabeza') }
  $t0 = Get-Date
  & "$R\dei.exe" bloque cortar --modelo $Q --desde $b[0] --hasta $b[1] --salida $f @sc
  if ($LASTEXITCODE -ne 0) { throw "cortar fallo $f" }
  $h = (Get-FileHash $f -Algorithm SHA256).Hash.ToLower()
  "$(Split-Path $f -Leaf) $((Get-Item $f).Length) $h $([math]::Round(((Get-Date)-$t0).TotalSeconds,1)) s" | Add-Content $out
}
'FIN' | Add-Content $out
