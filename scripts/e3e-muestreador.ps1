# E3e (corre en MELINA). Una fila por segundo al archivo, escrita en el momento.
# Uso: powershell -NoProfile -ExecutionPolicy Bypass -File e3e-muestreador.ps1 -Salida <csv> -Segundos <n>
# Solo ASCII. Los nombres de contador son los de la API (ingles) aunque Windows este en espanol.
param([Parameter(Mandatory)][string]$Salida, [int]$Segundos = 3600)
$Nombres = @(
    @('PhysicalDisk', 'Avg. Disk Bytes/Read', '_Total'),
    @('PhysicalDisk', 'Disk Reads/sec', '_Total'),
    @('PhysicalDisk', 'Disk Read Bytes/sec', '_Total'),
    @('PhysicalDisk', 'Disk Write Bytes/sec', '_Total'),
    @('PhysicalDisk', 'Avg. Disk Read Queue Length', '_Total'),
    @('PhysicalDisk', 'Current Disk Queue Length', '_Total'),
    @('Memory', 'Available MBytes', '')
)
$Cont = foreach ($n in $Nombres) { New-Object Diagnostics.PerformanceCounter($n[0], $n[1], $n[2]) }
$w = New-Object IO.StreamWriter($Salida, $false, (New-Object Text.UTF8Encoding($false)))
$w.AutoFlush = $true
$w.WriteLine('epoch_ms,avg_bytes_read,reads_s,read_bytes_s,write_bytes_s,avg_read_queue,current_queue,mem_disponible_mb')
$Cont | ForEach-Object { [void]$_.NextValue() }
$t0 = Get-Date
while (((Get-Date) - $t0).TotalSeconds -lt $Segundos) {
    Start-Sleep -Milliseconds 1000
    $ms = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
    $v = $Cont | ForEach-Object { [string]::Format([Globalization.CultureInfo]::InvariantCulture, '{0:0.###}', $_.NextValue()) }
    $w.WriteLine("$ms," + ($v -join ','))
}
$w.Close()
