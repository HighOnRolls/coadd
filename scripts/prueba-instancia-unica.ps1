# Prueba de punta a punta (M1): lanzar -> cerrar ventana -> lanzar de nuevo -> ventana visible -> Salir -> 0 procesos.
# Uso: powershell -NoProfile -ExecutionPolicy Bypass -File scripts\prueba-instancia-unica.ps1 -Carpeta <carpeta de binarios>
param([Parameter(Mandatory = $true)][string]$Carpeta)
$ErrorActionPreference = 'Stop'
Add-Type @'
using System; using System.Text; using System.Collections.Generic; using System.Runtime.InteropServices;
public static class Ventanas {
  delegate bool Cb(IntPtr h, IntPtr p);
  [DllImport("user32.dll")] static extern bool EnumWindows(Cb cb, IntPtr p);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  public static List<IntPtr> De(uint pid, bool soloVisibles) {
    var r = new List<IntPtr>();
    EnumWindows((h, p) => { uint q; GetWindowThreadProcessId(h, out q);
      var t = new StringBuilder(64); GetWindowText(h, t, 64);
      if (q == pid && t.ToString() == "Coadd" && (!soloVisibles || IsWindowVisible(h))) r.Add(h); return true; }, IntPtr.Zero);
    return r;
  }
}
'@
function Descendientes([int]$raiz) {
    $todos = Get-CimInstance Win32_Process
    $ids = @($raiz); $i = 0
    while ($i -lt $ids.Count) {
        $ids += @($todos | Where-Object { $_.ParentProcessId -eq $ids[$i] } | ForEach-Object { [int]$_.ProcessId })
        $i++
    }
    $ids | Select-Object -Unique
}
function Esperar($cond, $seg, $que) {
    $fin = (Get-Date).AddSeconds($seg)
    while ((Get-Date) -lt $fin) { if (& $cond) { return } Start-Sleep -Milliseconds 300 }
    throw "tiempo agotado: $que"
}
$datos = Join-Path $env:TEMP ("dei-m1-" + [guid]::NewGuid().ToString('N').Substring(0, 8))
New-Item -ItemType Directory -Force $datos | Out-Null
Set-Content (Join-Path $datos 'aviso-bandeja') '1'   # sin el cuadro de aviso de la primera vez
$exe = Join-Path $Carpeta 'dei-escritorio.exe'
$p1 = Start-Process $exe -ArgumentList '--carpeta', "`"$datos`"" -PassThru
$p1id = $p1.Id
try {
    Esperar { @(Descendientes $p1id).Count -ge 3 -and @([Ventanas]::De($p1id, $true)).Count -ge 1 } 60 'ventana inicial visible'
    "1. arranque: ventana visible; procesos del arbol: $(@(Descendientes $p1id).Count)"
    foreach ($h in [Ventanas]::De($p1id, $false)) { [Ventanas]::PostMessage($h, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null }  # WM_CLOSE
    Esperar { @([Ventanas]::De($p1id, $true)).Count -eq 0 } 10 'ventana oculta tras cerrar'
    "2. cerrar ventana: oculta (bandeja), proceso vivo: $(-not $p1.HasExited)"
    $p2 = Start-Process $exe -ArgumentList '--carpeta', "`"$datos`"" -PassThru
    Esperar { @([Ventanas]::De($p1id, $true)).Count -ge 1 } 15 'ventana visible tras segundo lanzamiento'
    Esperar { $p2.HasExited } 10 'el segundo lanzamiento debia salir'
    "3. segundo lanzamiento: ventana de la primera instancia visible; el segundo proceso salio (rc=$($p2.ExitCode))"
    $arbol = @(Descendientes $p1id)
    $puerto = (Get-NetTCPConnection -State Listen -OwningProcess ($arbol) -ErrorAction SilentlyContinue | Where-Object { $_.LocalPort -ge 8150 -and $_.LocalPort -le 8159 } | Select-Object -First 1).LocalPort
    "   puerto del nodo: $puerto"
    $tokenSesion = [regex]::Match((Invoke-WebRequest -UseBasicParsing "http://127.0.0.1:$puerto/").Content, 'window\.__TOKEN = "([0-9a-f]+)"').Groups[1].Value
    Invoke-WebRequest -UseBasicParsing -Method Post -Headers @{ 'X-Coadd-Token' = $tokenSesion } -Uri "http://127.0.0.1:$puerto/api/salir" -ContentType 'application/json' -Body '{}' | Out-Null
    Esperar { @($arbol | Where-Object { Get-Process -Id $_ -ErrorAction SilentlyContinue }).Count -eq 0 } 20 'todos los procesos terminados'
    "4. /api/salir: 0 procesos del arbol ($($arbol.Count) pids: escritorio, dei.exe, WebView2)"
    'OK'
}
finally {
    # solo por PID de lo lanzado aqui
    foreach ($x in @(Descendientes $p1id) + @($p1id)) { Stop-Process -Id $x -Force -ErrorAction SilentlyContinue }
    Remove-Item -Recurse -Force $datos -ErrorAction SilentlyContinue
}
