# Corredor T1.33 (corre en MELINA). Recibe un archivo de lista: una corrida por linea, "id|herramienta|argumentos".
# herramienta = lb (llama-bench) o dei (bloque medir --entero). Cada corrida guarda json crudo, stderr y contadores WMI.
param([string]$Lista, [string]$Salida)
$ErrorActionPreference = 'Continue'
$b = 'C:\Users\dei\dei-nodo'; $m = "$b\gpt-oss-120b-MXFP4.gguf"
New-Item -ItemType Directory -Force $Salida | Out-Null
$n = 0
foreach ($l in (Get-Content $Lista | Where-Object { $_ -and -not $_.StartsWith('#') })) {
    $p = $l.Split('|'); $n++; $id = '{0:00}-{1}' -f $n, $p[0]; $d = Join-Path $Salida $id
    New-Item -ItemType Directory -Force $d | Out-Null
    $m = if ($p[1].EndsWith('q')) { "$b\Qwen3-30B-A3B-Q6_K.gguf" } else { "$b\gpt-oss-120b-MXFP4.gguf" }; $p[1] = $p[1].TrimEnd('q')
    if ($p[1] -eq 'lb') { $exe = "$b\bin\llama-bench.exe"; $arg = "-m $m -p 0 $($p[2]) -o json" }
    else { $exe = "$b\dei-t133b.exe"; $arg = "bloque medir --entero $m $($p[2])" }
    if ($p.Count -gt 3 -and $p[3]) { Set-Item "env:$($p[3])" '1' } else { Remove-Item env:DEI_T133_ALEATORIO -EA 0 }
    $mu = Start-Process powershell -ArgumentList "-NoProfile -ExecutionPolicy Bypass -File $b\muestreo-t133.ps1 -Dir $d" -PassThru -WindowStyle Hidden
    Start-Sleep 2
    $t0 = Get-Date
    $pr = Start-Process $exe -ArgumentList $arg -RedirectStandardOutput "$d\salida.json" -RedirectStandardError "$d\err.txt" -NoNewWindow -PassThru -Wait
    $seg = ((Get-Date) - $t0).TotalSeconds
    New-Item "$d\parar" -ItemType File | Out-Null
    Start-Sleep 3
    "$id,$($p[1]),$($p[2]),$($t0.ToString('o')),$([math]::Round($seg,1))" | Add-Content "$Salida\corridas.csv"
}
'fin' | Set-Content "$Salida\FIN.txt"
