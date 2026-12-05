# E3a - microbenchmark del NVMe sin cache del sistema (FILE_FLAG_NO_BUFFERING). Corre en MELINA.
# Uso: powershell -File e3a-nvme.ps1 -Gguf <ruta> -Salida <csv> [-Segundos 30] [-Vueltas 3]
# Casos: a = 64 KiB QD1 azar; b = 4,4 MB de a uno; c = 12 lecturas de 4,4 MB en paralelo (12 hilos). Solo ASCII.
param([Parameter(Mandatory)][string]$Gguf, [Parameter(Mandatory)][string]$Salida, [int]$Segundos = 30, [int]$Vueltas = 3)
Add-Type -TypeDefinition @'
using System; using System.IO; using System.Threading; using System.Diagnostics; using System.Runtime.InteropServices; using Microsoft.Win32.SafeHandles;
public static class Nvme {
  [StructLayout(LayoutKind.Sequential)] struct OVL { public IntPtr Internal, InternalHigh; public uint Offset, OffsetHigh; public IntPtr hEvent; }
  [DllImport("kernel32.dll", SetLastError=true, CharSet=CharSet.Unicode)] static extern SafeFileHandle CreateFile(string n, uint acc, uint share, IntPtr sec, uint disp, uint flags, IntPtr t);
  [DllImport("kernel32.dll", SetLastError=true)] static extern bool ReadFile(SafeFileHandle h, IntPtr buf, uint n, out uint leidos, ref OVL o);
  [DllImport("kernel32.dll", SetLastError=true)] static extern IntPtr VirtualAlloc(IntPtr a, UIntPtr sz, uint tipo, uint prot);
  [DllImport("kernel32.dll", SetLastError=true)] static extern bool GetFileSizeEx(SafeFileHandle h, out long sz);
  public static long Tam(string ruta) { var h = CreateFile(ruta, 0x80000000, 7, IntPtr.Zero, 3, 0x20000000, IntPtr.Zero); long s; GetFileSizeEx(h, out s); h.Close(); return s; }
  // Devuelve bytes totales leidos; cada lectura se escribe a w (CSV) en el momento.
  public static long Caso(string ruta, string caso, int vuelta, int segundos, uint bytes, int hilos, StreamWriter w, int semilla) {
    long total = 0; var sw = Stopwatch.StartNew(); long fin = segundos * 1000L; var th = new Thread[hilos]; long size = Tam(ruta);
    for (int i = 0; i < hilos; i++) { int id = i; th[i] = new Thread(() => {
      var h = CreateFile(ruta, 0x80000000, 7, IntPtr.Zero, 3, 0x20000000, IntPtr.Zero);
      if (h.IsInvalid) throw new Exception("CreateFile " + Marshal.GetLastWin32Error());
      IntPtr buf = VirtualAlloc(IntPtr.Zero, (UIntPtr)bytes, 0x3000, 4); var rnd = new Random(semilla * 1000 + vuelta * 100 + id); long celdas = (size - bytes) / 4096; int n = 0;
      while (sw.ElapsedMilliseconds < fin) {
        long off = (long)(rnd.NextDouble() * celdas) * 4096; var o = new OVL(); o.Offset = (uint)(off & 0xFFFFFFFF); o.OffsetHigh = (uint)(off >> 32); uint got;
        long t0 = sw.ElapsedTicks; bool ok = ReadFile(h, buf, bytes, out got, ref o); long t1 = sw.ElapsedTicks;
        if (!ok) throw new Exception("ReadFile " + Marshal.GetLastWin32Error() + " off " + off);
        Interlocked.Add(ref total, got);
        string l = caso + "," + vuelta + "," + id + "," + (t0 * 1000000L / Stopwatch.Frequency) + "," + off + "," + got + "," + ((t1 - t0) * 1000000L / Stopwatch.Frequency);
        lock (w) { w.WriteLine(l); if ((++n & 255) == 0) w.Flush(); }
      } h.Close(); }); th[i].Start(); }
    foreach (var t in th) t.Join(); lock (w) { w.Flush(); } return total;
  }
}
'@
$w = New-Object IO.StreamWriter($Salida, $false, (New-Object Text.UTF8Encoding($false)))
$w.WriteLine('caso,vuelta,hilo,t_us,offset,bytes,dur_us')
$Franja = 4407296   # 4406400 B (franja de experto MXFP4 de gpt-oss) redondeado a 4096
$casos = @{ a = @(65536, 1); b = @($Franja, 1); c = @($Franja, 12) }
$rots = @(@('a', 'b', 'c'), @('b', 'c', 'a'), @('c', 'a', 'b'))
for ($v = 1; $v -le $Vueltas; $v++) {
    $rot = $rots[($v - 1) % 3]
    foreach ($k in $rot) {
        $t = [Nvme]::Caso($Gguf, $k, $v, $Segundos, $casos[$k][0], $casos[$k][1], $w, 7)
        Write-Output ("vuelta {0} caso {1}: {2:F1} MB/s" -f $v, $k, ($t / 1e6 / $Segundos))
    }
}
$w.Close()
