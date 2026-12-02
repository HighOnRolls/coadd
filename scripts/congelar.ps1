# Congela un proceso con NtSuspendProcess y lo reanuda con NtResumeProcess tras N segundos (T2.7).
# Simula un corte de Wi-Fi: el proceso queda vivo, con los sockets abiertos, pero mudo. No descarga nada.
# Uso: scripts/congelar.ps1 -Id <pid> -Segundos 60
param(
    [Parameter(Mandatory = $true)][int]$Id,
    [int]$Segundos = 60
)
$ErrorActionPreference = 'Stop'
Add-Type -Namespace T27 -Name Nt -MemberDefinition @'
[DllImport("ntdll.dll")] public static extern int NtSuspendProcess(IntPtr h);
[DllImport("ntdll.dll")] public static extern int NtResumeProcess(IntPtr h);
'@
$p = Get-Process -Id $Id
$h = $p.Handle
$t0 = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
$r = [T27.Nt]::NtSuspendProcess($h)
if ($r -ne 0) { throw "NtSuspendProcess dio $r" }
Write-Output "congelado,$Id,$t0"
try { Start-Sleep -Seconds $Segundos }
finally {
    $r = [T27.Nt]::NtResumeProcess($h)
    $t1 = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
    Write-Output "reanudado,$Id,$t1,resultado=$r"
}
