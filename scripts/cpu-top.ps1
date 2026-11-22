# Top 10 de procesos por CPU en % (dos muestras separadas 3 s; delta de CPU / 3 s / nucleos logicos).
# Uso: powershell -ExecutionPolicy Bypass -File scripts\cpu-top.ps1
# Get-Process .CPU son segundos acumulados, no un porcentaje. Solo ASCII a proposito (PowerShell 5.1).
$n = [Environment]::ProcessorCount
$a = @{}; Get-Process | ForEach-Object { if ($null -ne $_.CPU) { $a[$_.Id] = $_.CPU } }
Start-Sleep -Seconds 3
Get-Process | Where-Object { $null -ne $_.CPU -and $a.ContainsKey($_.Id) } |
    ForEach-Object { [pscustomobject]@{ Nombre = $_.Name; Id = $_.Id; CPU_pct = [math]::Round((($_.CPU - $a[$_.Id]) / 3) / $n * 100, 1) } } |
    Sort-Object CPU_pct -Descending | Select-Object -First 10 | Format-Table -AutoSize
