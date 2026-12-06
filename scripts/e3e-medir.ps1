# E3e (corre en MELINA): leer expertos en paralelo acelera el disco con la RAM llena? Solo ASCII.
# Uso: powershell -NoProfile -ExecutionPolicy Bypass -File e3e-medir.ps1 -Gguf <ruta> -Dir <carpeta salida> [-Grupos 50] [-Reps 3] [-LibreMB 300]
# Brazos: a = mmap 1 hilo; b = mmap 8 hilos (4 regiones x 2 tramos); c = mmap + PrefetchVirtualMemory; d = ReadFile 4 MB (buffered).
# Cada (brazo, repeticion) usa 200 regiones de 13 MiB distintas (sin repetir en toda la corrida), semilla fija.
param([Parameter(Mandatory)][string]$Gguf, [Parameter(Mandatory)][string]$Dir, [int]$Grupos = 50, [int]$Reps = 3, [int]$LibreMB = 300, [int]$Semilla = 7)
Add-Type -TypeDefinition @'
using System; using System.IO; using System.Threading; using System.Diagnostics; using System.Runtime.InteropServices; using System.Collections.Generic;
public static class E3e {
  [StructLayout(LayoutKind.Sequential)] struct MEMSTATUS { public uint len, load; public ulong totalPhys, availPhys, totalPage, availPage, totalVirt, availVirt, availExt; }
  [StructLayout(LayoutKind.Sequential)] struct RANGO { public IntPtr ptr; public UIntPtr tam; }
  [DllImport("kernel32.dll")] static extern bool GlobalMemoryStatusEx(ref MEMSTATUS m);
  [DllImport("kernel32.dll", SetLastError=true, CharSet=CharSet.Unicode)] static extern IntPtr CreateFile(string n, uint acc, uint share, IntPtr sec, uint disp, uint flags, IntPtr t);
  [DllImport("kernel32.dll", SetLastError=true)] static extern bool GetFileSizeEx(IntPtr h, out long sz);
  [DllImport("kernel32.dll", SetLastError=true)] static extern IntPtr CreateFileMapping(IntPtr h, IntPtr a, uint prot, uint hi, uint lo, string n);
  [DllImport("kernel32.dll", SetLastError=true)] static extern IntPtr MapViewOfFile(IntPtr m, uint acc, uint hi, uint lo, UIntPtr n);
  [DllImport("kernel32.dll", SetLastError=true)] static extern bool UnmapViewOfFile(IntPtr p);
  [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
  [DllImport("kernel32.dll", SetLastError=true)] static extern bool ReadFile(IntPtr h, IntPtr buf, uint n, out uint leidos, ref OVL o);
  [DllImport("kernel32.dll", SetLastError=true)] static extern IntPtr VirtualAlloc(IntPtr a, UIntPtr sz, uint tipo, uint prot);
  [DllImport("kernel32.dll")] static extern bool VirtualFree(IntPtr a, UIntPtr sz, uint tipo);
  [DllImport("kernel32.dll")] static extern IntPtr GetCurrentProcess();
  [DllImport("kernel32.dll", SetLastError=true)] static extern bool SetProcessWorkingSetSize(IntPtr p, UIntPtr min, UIntPtr max);
  [DllImport("kernel32.dll", SetLastError=true)] static extern bool VirtualLock(IntPtr a, UIntPtr n);
  public static bool bloqueo = false;
  [DllImport("kernel32.dll", SetLastError=true)] static extern bool PrefetchVirtualMemory(IntPtr proc, UIntPtr n, [In] RANGO[] r, uint flags);
  [StructLayout(LayoutKind.Sequential)] struct OVL { public IntPtr Internal, InternalHigh; public uint Offset, OffsetHigh; public IntPtr hEvent; }
  public const long Region = 13L * 1024 * 1024;  // 13 MiB, multiplo de 4096
  static List<IntPtr> relleno = new List<IntPtr>();
  public static long FreeMB() { var m = new MEMSTATUS(); m.len = (uint)Marshal.SizeOf(typeof(MEMSTATUS)); GlobalMemoryStatusEx(ref m); return (long)(m.availPhys >> 20); }
  public static long TotalMB() { var m = new MEMSTATUS(); m.len = (uint)Marshal.SizeOf(typeof(MEMSTATUS)); GlobalMemoryStatusEx(ref m); return (long)(m.totalPhys >> 20); }
  public static long RellenoMB() { return relleno.Count * 64L; }
  // Ocupa RAM en trozos de 64 MiB (tocados) hasta dejar <= libreMB disponibles (disponible incluye la cache del sistema).
  // El relleno se bloquea (VirtualLock, WS minimo 13,5 GB; con 15,1 GB da error 1450) para que no se pagine; tope 13,4 GB.
  public static void Rellenar(long libreMB) {
    if (!bloqueo) { bloqueo = SetProcessWorkingSetSize(GetCurrentProcess(), (UIntPtr)(13500UL << 20), (UIntPtr)(14300UL << 20)); if (!bloqueo) Console.WriteLine("SetProcessWorkingSetSize fallo " + Marshal.GetLastWin32Error()); }
    while (FreeMB() > libreMB && relleno.Count * 64L < 13440) {
      IntPtr p = VirtualAlloc(IntPtr.Zero, (UIntPtr)(64UL << 20), 0x3000, 4); if (p == IntPtr.Zero) break;
      for (long o = 0; o < (64L << 20); o += 4096) Marshal.WriteByte(p, (int)o, 1);
      if (bloqueo && !VirtualLock(p, (UIntPtr)(64UL << 20))) { Console.WriteLine("VirtualLock fallo " + Marshal.GetLastWin32Error() + " tras " + relleno.Count * 64L + " MB"); VirtualFree(p, UIntPtr.Zero, 0x8000); break; }
      relleno.Add(p);
    }
  }
  public static void Liberar() { foreach (var p in relleno) VirtualFree(p, UIntPtr.Zero, 0x8000); relleno.Clear(); }
  public static long Tam(string ruta) { var h = CreateFile(ruta, 0x80000000, 7, IntPtr.Zero, 3, 0, IntPtr.Zero); long s; GetFileSizeEx(h, out s); CloseHandle(h); return s; }
  // Corre un brazo sobre las regiones (offsets). Una fila CSV por grupo de 4 regiones, escrita en el momento.
  public static void Brazo(string ruta, string brazo, int rep, long[] offs, StreamWriter w, int hilosB) {
    long size = Tam(ruta); var sw = Stopwatch.StartNew();
    IntPtr h = CreateFile(ruta, 0x80000000, 7, IntPtr.Zero, 3, 0, IntPtr.Zero); if (h == new IntPtr(-1)) throw new Exception("CreateFile " + Marshal.GetLastWin32Error());
    IntPtr map = IntPtr.Zero, vista = IntPtr.Zero, buf = IntPtr.Zero; const uint Paso = 4 << 20;
    if (brazo != "d") {
      map = CreateFileMapping(h, IntPtr.Zero, 2, 0, 0, null); if (map == IntPtr.Zero) throw new Exception("CreateFileMapping " + Marshal.GetLastWin32Error());
      vista = MapViewOfFile(map, 4, 0, 0, UIntPtr.Zero); if (vista == IntPtr.Zero) throw new Exception("MapViewOfFile " + Marshal.GetLastWin32Error());
    } else buf = VirtualAlloc(IntPtr.Zero, (UIntPtr)Paso, 0x3000, 4);
    long suma = 0;
    for (int g = 0; g + 4 <= offs.Length; g += 4) {
      long t0 = sw.ElapsedTicks;
      if (brazo == "a") { for (int i = 0; i < 4; i++) suma += Tocar2(vista, offs[g + i], Region); }
      else if (brazo == "b") {
        var th = new Thread[hilosB]; long[] sr = new long[hilosB]; int tr = hilosB / 4; long tramo = Region / tr; 
        tramo = (tramo / 4096) * 4096;
        for (int k = 0; k < hilosB; k++) { int kk = k; th[k] = new Thread(() => { int reg = kk / tr, par = kk % tr; long ini = offs[g + reg] + par * tramo; long len = (par == tr - 1) ? Region - par * tramo : tramo; sr[kk] = Tocar2(vista, ini, len); }); th[k].Start(); }
        foreach (var t in th) t.Join(); foreach (var x in sr) suma += x;
      }
      else if (brazo == "c") {
        var r = new RANGO[4]; for (int i = 0; i < 4; i++) { r[i].ptr = new IntPtr(vista.ToInt64() + offs[g + i]); r[i].tam = (UIntPtr)(ulong)Region; }
        if (!PrefetchVirtualMemory(GetCurrentProcess(), (UIntPtr)4, r, 0)) throw new Exception("Prefetch " + Marshal.GetLastWin32Error());
        for (int i = 0; i < 4; i++) suma += Tocar2(vista, offs[g + i], Region);
      }
      else { // d: ReadFile 4 MB por llamada a un bufer propio
        for (int i = 0; i < 4; i++) { for (long o = 0; o < Region; o += Paso) { long n = Math.Min(Paso, Region - o); long off = offs[g + i] + o; var ov = new OVL(); ov.Offset = (uint)(off & 0xFFFFFFFF); ov.OffsetHigh = (uint)(off >> 32); uint got;
          if (!ReadFile(h, buf, (uint)n, out got, ref ov) || got != n) throw new Exception("ReadFile " + Marshal.GetLastWin32Error() + " got " + got); suma += Marshal.ReadByte(buf); } }
      }
      long t1 = sw.ElapsedTicks;
      long iniUs = t0 * 1000000L / Stopwatch.Frequency, durUs = (t1 - t0) * 1000000L / Stopwatch.Frequency;
      w.WriteLine(brazo + "," + rep + "," + (g / 4) + "," + DateTimeOffset.UtcNow.ToUnixTimeMilliseconds() + "," + durUs + "," + (4 * Region) + "," + FreeMB()); w.Flush();
    }
    if (vista != IntPtr.Zero) UnmapViewOfFile(vista); if (map != IntPtr.Zero) CloseHandle(map); if (buf != IntPtr.Zero) VirtualFree(buf, UIntPtr.Zero, 0x8000); CloseHandle(h);
    if (suma == -1) Console.WriteLine("x");
  }
  static long Tocar2(IntPtr vista, long off, long len) { long s = 0; long b = vista.ToInt64(); for (long o = off; o < off + len; o += 4096) s += Marshal.ReadByte(new IntPtr(b + o)); return s; }
  // Permutacion de las casillas de 13 MiB del archivo, semilla fija (Fisher-Yates).
  public static long[] Casillas(long size, int semilla, int cuantas) {
    long n = size / Region; var idx = new long[n]; for (long i = 0; i < n; i++) idx[i] = i; var rnd = new Random(semilla);
    for (long i = n - 1; i > 0; i--) { long j = (long)(rnd.NextDouble() * (i + 1)); var t = idx[i]; idx[i] = idx[j]; idx[j] = t; }
    var r = new long[cuantas]; for (int i = 0; i < cuantas; i++) r[i] = idx[i] * Region; return r;
  }
}
'@
$null = New-Item -ItemType Directory -Force $Dir
$brazos = @('a', 'b', 'c', 'd'); $nreg = $Grupos * 4
$size = [E3e]::Tam($Gguf)
$todas = [E3e]::Casillas($size, $Semilla, $nreg * $brazos.Count * $Reps)   # sin repetir en toda la corrida
$w = New-Object IO.StreamWriter((Join-Path $Dir 'grupos.csv'), $false, (New-Object Text.UTF8Encoding($false)))
$w.WriteLine('brazo,rep,grupo,epoch_ms,dur_us,bytes,libre_mb_despues')
$lg = New-Object IO.StreamWriter((Join-Path $Dir 'brazos.csv'), $false, (New-Object Text.UTF8Encoding($false)))
$lg.WriteLine('brazo,rep,epoch_ms_ini,epoch_ms_fin,libre_mb_antes,relleno_mb,regiones_primera_off')
"gguf=$Gguf size=$size ram_total_mb=$([E3e]::TotalMB()) libre_mb=$([E3e]::FreeMB())"
$ejecutadas = 0
try {
    for ($rep = 1; $rep -le $Reps; $rep++) {
        $rot = @(); for ($i = 0; $i -lt 4; $i++) { $rot += $brazos[(($i + $rep - 1) % 4)] }   # orden rotado por repeticion
        foreach ($b in $rot) {
            $id = ([array]::IndexOf($brazos, $b)) * $Reps + ($rep - 1)
            $offs = New-Object 'long[]' $nreg; [Array]::Copy($todas, $id * $nreg, $offs, 0, $nreg)
            [E3e]::Rellenar($LibreMB)
            $lib = [E3e]::FreeMB(); $ini = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
            [E3e]::Brazo($Gguf, $b, $rep, $offs, $w, 8)
            $fin = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
            $lg.WriteLine("$b,$rep,$ini,$fin,$lib,$([E3e]::RellenoMB()),$($offs[0])"); $lg.Flush()
            "rep $rep brazo $b libre_antes_mb=$lib relleno_mb=$([E3e]::RellenoMB()) dur_s=$(($fin - $ini) / 1000.0)"
        }
    }
} finally { $w.Close(); $lg.Close(); [E3e]::Liberar() }
