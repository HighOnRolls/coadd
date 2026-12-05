# T2.18: pico de comprometido con archivo FRIO (se expulsa del cache leyendo otro archivo de 25 GB): prefetch solo / tocar paginas solo.
$mk='C:\DEI\t218-F-marcas.txt'; $cs='C:\DEI\t218-F-muestreo.csv'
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
  public static long TocarTodo(){ long s=0; for(long o=0;o<len;o+=4096){ s+=va.ReadByte(o); } return s; }
  public static void Soltar(){ va.Dispose(); mf.Dispose(); }
  public static long Leer(string path){ long t=0; byte[] b=new byte[1<<20]; using(var f=new FileStream(path,FileMode.Open,FileAccess.Read,FileShare.Read,1<<20,FileOptions.SequentialScan)){ int n; while((n=f.Read(b,0,b.Length))>0) t+=n; } return t; }
}
"@
$f='C:\Users\dei\dei-nodo\fase2\q6-18-35.gguf'; $g='C:\Users\dei\dei-nodo\Qwen3-30B-A3B-Q6_K.gguf'
M 'E1_EXPULSAR'; $null=[P]::Leer($g); M 'E1_EXPULSADO'; Start-Sleep 3
M 'F1_MAPEAR'; [P]::Mapear($f); Start-Sleep 4
M 'F1_PREFETCH_FRIO'; $ok=[P]::Prefetch(); M "F1_PREFETCH_FIN ok=$ok"; Start-Sleep 6
M 'F1_SOLTAR'; [P]::Soltar(); Start-Sleep 5
M 'E2_EXPULSAR'; $null=[P]::Leer($g); M 'E2_EXPULSADO'; Start-Sleep 3
M 'F2_MAPEAR'; [P]::Mapear($f); Start-Sleep 4
M 'F2_TOCAR_FRIO'; $null=[P]::TocarTodo(); M 'F2_TOCADO'; Start-Sleep 6
M 'F2_SOLTAR'; [P]::Soltar(); Start-Sleep 5
M 'FIN'; Start-Sleep 3
Stop-Process $m.Id -Force
