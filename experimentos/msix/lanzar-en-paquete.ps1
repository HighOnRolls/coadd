# T4.0b: lanza un .exe con la identidad de un paquete MSIX registrado (CreateProcess con
# PROC_THREAD_ATTRIBUTE_PACKAGE_FULL_NAME, lo mismo que hace Invoke-CommandInDesktopPackage por dentro).
# Se usa porque en esta PC la activacion normal (shell:AppsFolder, ActivateApplication) no arranca el .exe
# y Invoke-CommandInDesktopPackage se cae con AccessViolationException (ver docs/reportes/T4.0b.md).
# Uso: powershell -NoProfile -ExecutionPolicy Bypass -File lanzar-en-paquete.ps1 -NombrePaquete <PackageFullName> -Exe <ruta> [-Argumentos '--puerto 8160'] [-Carpeta <cwd>]
# Escribe el PID en la salida. Solo ASCII: Windows PowerShell 5.1 lee los .ps1 sin BOM como ANSI.
param(
    [Parameter(Mandatory = $true)][string]$NombrePaquete,
    [Parameter(Mandatory = $true)][string]$Exe,
    [string]$Argumentos = '',
    [string]$Carpeta = ''
)
$ErrorActionPreference = 'Stop'
if (-not $Carpeta) { $Carpeta = Split-Path $Exe -Parent }
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class LanzadorMsix {
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    struct STARTUPINFO { public int cb; public string lpReserved, lpDesktop, lpTitle; public int dwX, dwY, dwXSize, dwYSize, dwXCountChars, dwYCountChars, dwFillAttribute, dwFlags; public short wShowWindow, cbReserved2; public IntPtr lpReserved2, hStdInput, hStdOutput, hStdError; }
    [StructLayout(LayoutKind.Sequential)]
    struct STARTUPINFOEX { public STARTUPINFO StartupInfo; public IntPtr lpAttributeList; }
    [StructLayout(LayoutKind.Sequential)]
    struct PROCESS_INFORMATION { public IntPtr hProcess, hThread; public int dwProcessId, dwThreadId; }
    [DllImport("kernel32.dll", SetLastError = true)] static extern bool InitializeProcThreadAttributeList(IntPtr l, int n, int f, ref IntPtr size);
    [DllImport("kernel32.dll", SetLastError = true)] static extern bool UpdateProcThreadAttribute(IntPtr l, uint f, IntPtr attr, IntPtr v, IntPtr size, IntPtr prev, IntPtr ret);
    [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Unicode)] static extern bool CreateProcessW(string app, string cmd, IntPtr pa, IntPtr ta, bool inh, uint flags, IntPtr env, string cwd, ref STARTUPINFOEX si, out PROCESS_INFORMATION pi);
    public static int Lanzar(string paquete, string exe, string args, string cwd) {
        IntPtr size = IntPtr.Zero;
        InitializeProcThreadAttributeList(IntPtr.Zero, 1, 0, ref size);
        IntPtr lista = Marshal.AllocHGlobal(size);
        if (!InitializeProcThreadAttributeList(lista, 1, 0, ref size)) throw new Exception("InitializeProcThreadAttributeList " + Marshal.GetLastWin32Error());
        IntPtr nombre = Marshal.StringToHGlobalUni(paquete);
        // 0x00020015 = PROC_THREAD_ATTRIBUTE_PACKAGE_FULL_NAME; el tamano es en bytes, con el nulo final.
        if (!UpdateProcThreadAttribute(lista, 0, (IntPtr)0x00020015, nombre, (IntPtr)((paquete.Length + 1) * 2), IntPtr.Zero, IntPtr.Zero)) throw new Exception("UpdateProcThreadAttribute " + Marshal.GetLastWin32Error());
        var si = new STARTUPINFOEX();
        si.StartupInfo.cb = Marshal.SizeOf(typeof(STARTUPINFOEX));
        si.lpAttributeList = lista;
        PROCESS_INFORMATION pi;
        // 0x00080000 = EXTENDED_STARTUPINFO_PRESENT
        string cmd = "\"" + exe + "\"" + (args.Length > 0 ? " " + args : "");
        if (!CreateProcessW(exe, cmd, IntPtr.Zero, IntPtr.Zero, false, 0x00080000, IntPtr.Zero, cwd, ref si, out pi)) throw new Exception("CreateProcessW " + Marshal.GetLastWin32Error());
        return pi.dwProcessId;
    }
}
'@
[LanzadorMsix]::Lanzar($NombrePaquete, $Exe, $Argumentos, $Carpeta)



