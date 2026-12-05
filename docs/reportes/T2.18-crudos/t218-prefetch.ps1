# T2.18: aisla la causa del pico de comprometido: mapear un archivo solo lectura con y sin PrefetchVirtualMemory / tocar paginas.
$mk='C:\DEI\t218-P-marcas.txt'; $cs='C:\DEI\t218-P-muestreo.csv'
Remove-Item $mk,$cs -EA SilentlyContinue
function M($t){ Add-Content $mk $t }
M 'INICIO'
$m=Start-Process powershell -ArgumentList '-NoProfile','-ExecutionPolicy','Bypass','-File','C:\DEI\t218-muestreo2.ps1','-Salida',$cs,'-Marcas',$mk -PassThru -WindowStyle Hidden
Start-Sleep 4
Add-Type -TypeDefinition @"
using System; using System.IO; using System.IO.MemoryMappedFiles; using System.Runtime.InteropServices;
public static class P {
  [StructLayout(LayoutKind.Sequential)] public struct E { public IntPtr va; public UIntPtr n; }
  [DllImport("kernel32.dll")] static extern bool PrefetchVirtualMemory(IntPtr h, UIntPtr cnt, ref E e, uint f);
  [DllImport("kernel32.dll")] static extern IntPtr GetCurrentProcess();
  public static MemoryMappedFile mf; public static MemoryMappedViewAccessor va; public static long len; public static IntPtr ptr;
  public static void Mapear(string path){ len=new FileInfo(path).Length; mf=MemoryMappedFile.CreateFromFile(path,FileMode.Open,null,0,MemoryMappedFileAccess.Read); va=mf.CreateViewAccessor(0,0,MemoryMappedFileAccess.Read); ptr=va.SafeMemoryMappedViewHandle.DangerousGetHandle(); }
  public static bool Prefetch(){ E e=new E(); e.va=ptr; e.n=(UIntPtr)(ulong)len; return PrefetchVirtualMemory(GetCurrentProcess(),(UIntPtr)1,ref e,0); }
  public static long Tocar(){ long s=0; for(long o=0;o<len;o+=4096){ s+=Marshal.ReadByte(ptr,(int)(o>>12<<12>int.MaxValue?0:0)); } return s; }
  public static long TocarTodo(){ long s=0; byte[] b=new byte[1]; for(long o=0;o<len;o+=4096){ s+=va.ReadByte(o); } return s; }
  public static void Soltar(){ va.Dispose(); mf.Dispose(); }
}
"@
$f='C:\Users\dei\dei-nodo\fase2\q6-18-35.gguf'
M 'T1_MAPEAR'; [P]::Mapear($f); Start-Sleep 5
M 'T1_TOCAR_PAGINAS'; $null=[P]::TocarTodo(); M 'T1_TOCADO'; Start-Sleep 6
M 'T1_SOLTAR'; [P]::Soltar(); Start-Sleep 6
M 'T2_MAPEAR'; [P]::Mapear($f); Start-Sleep 5
M 'T2_PREFETCH'; $ok=[P]::Prefetch(); M "T2_PREFETCH_FIN ok=$ok"; Start-Sleep 6
M 'T2_SOLTAR'; [P]::Soltar(); Start-Sleep 6
M 'FIN'; Start-Sleep 3
Stop-Process $m.Id -Force
