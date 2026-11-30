param([string]$Salida,[int]$Seg,[string]$Proc)
$ProgressPreference='SilentlyContinue'
Add-Type -AssemblyName Microsoft.VisualBasic
't,libre_mb,ws_mb,priv_mb,cpu_s' | Set-Content $Salida -Encoding ascii
$fin=(Get-Date).AddSeconds($Seg)
while((Get-Date) -lt $fin){
  $ci=New-Object Microsoft.VisualBasic.Devices.ComputerInfo
  $p=Get-Process -Name $Proc -EA 0 | Select -First 1
  $ws=0;$pv=0;$cpu=0; if($p){$ws=[math]::Round($p.WorkingSet64/1MB);$pv=[math]::Round($p.PrivateMemorySize64/1MB);$cpu=[math]::Round($p.TotalProcessorTime.TotalSeconds,1)}
  Add-Content $Salida ("{0},{1},{2},{3},{4}" -f (Get-Date -Format o),[math]::Round($ci.AvailablePhysicalMemory/1MB),$ws,$pv,$cpu)
  Start-Sleep 2
}
