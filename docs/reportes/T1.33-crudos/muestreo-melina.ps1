# Muestreador T1.33 (corre en MELINA, usuario sin permisos de WMI de rendimiento): cada 1 s escribe, por proceso
# llama-bench/dei*, PageFaultCount y WorkingSet (psapi GetProcessMemoryInfo) y los bytes leidos por ReadFile
# (kernel32 GetProcessIoCounters), mas la RAM libre. Cada muestra va al archivo en el momento. Parar: crear <Dir>\parar.
param([string]$Dir)
Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices;
public static class Cnt {
  [StructLayout(LayoutKind.Sequential)] public struct PMC { public uint cb, PageFaultCount; public UIntPtr PeakWorkingSetSize, WorkingSetSize, QuotaPeakPagedPoolUsage, QuotaPagedPoolUsage, QuotaPeakNonPagedPoolUsage, QuotaNonPagedPoolUsage, PagefileUsage, PeakPagefileUsage; }
  [StructLayout(LayoutKind.Sequential)] public struct IOC { public ulong ReadOp, WriteOp, OtherOp, ReadBytes, WriteBytes, OtherBytes; }
  [DllImport("psapi.dll")] public static extern bool GetProcessMemoryInfo(IntPtr h, out PMC p, uint cb);
  [DllImport("kernel32.dll")] public static extern bool GetProcessIoCounters(IntPtr h, out IOC c);
}
'@
New-Item -ItemType Directory -Force $Dir | Out-Null
$o = Join-Path $Dir 'contadores.csv'
if (-not (Test-Path $o)) { 'ts,nombre,pid,page_faults,working_set,read_bytes,read_ops' | Set-Content $o }
while (-not (Test-Path (Join-Path $Dir 'parar'))) {
    $ts = Get-Date -Format 'o'
    foreach ($p in (Get-Process | Where-Object { $_.Name -like 'llama-bench*' -or $_.Name -like 'dei*' })) {
        $pm = New-Object Cnt+PMC; $pm.cb = [Runtime.InteropServices.Marshal]::SizeOf($pm); $io = New-Object Cnt+IOC
        if ([Cnt]::GetProcessMemoryInfo($p.Handle, [ref]$pm, $pm.cb) -and [Cnt]::GetProcessIoCounters($p.Handle, [ref]$io)) {
            "$ts,$($p.Name),$($p.Id),$($pm.PageFaultCount),$($pm.WorkingSetSize),$($io.ReadBytes),$($io.ReadOp)" | Add-Content $o
        }
    }
    Start-Sleep -Seconds 1
}
