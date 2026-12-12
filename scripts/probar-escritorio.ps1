# Prueba manual automatizada de dei-escritorio (T4.1). Escenarios A (cerrar ventana, Salir por API) y B (matar a la fuerza).
# Necesita dei.exe junto a dei-escritorio.exe. Solo toca los PID que lanza. Sin MELINA ni relay.
# Uso: powershell -NoProfile -ExecutionPolicy Bypass -File scripts\probar-escritorio.ps1 -Carpeta <dir con los .exe> [-Captura <png>]
param(
    [Parameter(Mandatory)][string]$Carpeta,
    [string]$Captura = 'D:\dev\tmp\escritorio-captura.png'
)
$ErrorActionPreference = 'Stop'
$exe = Join-Path $Carpeta 'dei-escritorio.exe'
if (-not (Test-Path (Join-Path $Carpeta 'dei.exe'))) { throw 'falta dei.exe junto a dei-escritorio.exe' }

function Get-Hijos([int]$padre) {
    @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$padre" | Where-Object { $_.Name -eq 'dei.exe' })
}
function Get-Puerto([int]$limiteS) {
    $fin = (Get-Date).AddSeconds($limiteS)
    while ((Get-Date) -lt $fin) {
        foreach ($pt in 8150..8159) {
            # Primero un connect rapido: Invoke-WebRequest con excepcion tarda ~1 s por puerto cerrado.
            $c = New-Object System.Net.Sockets.TcpClient
            $abierto = $c.ConnectAsync('127.0.0.1', $pt).Wait(150) -and $c.Connected
            $c.Close()
            if (-not $abierto) { continue }
            try {
                $r = Invoke-WebRequest -UseBasicParsing -TimeoutSec 1 "http://127.0.0.1:$pt/api/estado"
                if ($r.StatusCode -eq 200) { return $pt }
            } catch { }
        }
        Start-Sleep -Milliseconds 300
    }
    return 0
}
function Start-Escritorio([string]$datos) {
    Remove-Item -Recurse -Force $datos -ErrorAction SilentlyContinue
    New-Item -ItemType Directory $datos | Out-Null
    Start-Process -FilePath $exe -ArgumentList @('--carpeta', "`"$datos`"") -PassThru
}
function Get-Vivo([int]$id) { [bool](Get-Process -Id $id -ErrorAction SilentlyContinue) }

# ---------- A ----------
$datosA = 'D:\dev\tmp\esc-prueba-a'
$t0 = Get-Date
$p = Start-Escritorio $datosA
$puerto = Get-Puerto 25
"A1 arranque: puerto=$puerto en $([int]((Get-Date) - $t0).TotalMilliseconds) ms"
if ($puerto -eq 0) { Stop-Process -Id $p.Id -Force; throw 'el hijo no respondio' }
$hijos = @(Get-Hijos $p.Id)
"A2 hijos dei.exe del escritorio: $($hijos.Count) (pid $($hijos.ProcessId -join ','))"
$pagina = (Invoke-WebRequest -UseBasicParsing "http://127.0.0.1:$puerto/").Content
"A3 pagina local: $($pagina.Length) bytes, contiene 'DEI': $($pagina -match 'DEI')"
Start-Sleep -Seconds 3
$p.Refresh()
"A4 ventana: titulo='$($p.MainWindowTitle)' handle=$($p.MainWindowHandle)"
try {
    Add-Type -AssemblyName System.Windows.Forms, System.Drawing
    $b = [System.Windows.Forms.SystemInformation]::VirtualScreen
    $bmp = New-Object System.Drawing.Bitmap $b.Width, $b.Height
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($b.Left, $b.Top, 0, 0, $bmp.Size)
    $bmp.Save($Captura, [System.Drawing.Imaging.ImageFormat]::Png)
    "A5 captura de pantalla: $Captura"
} catch { "A5 captura fallo: $($_.Exception.Message)" }
$null = $p.CloseMainWindow()
Start-Sleep -Seconds 2
$p.Refresh()
"A6 tras cerrar la ventana: escritorio vivo=$(Get-Vivo $p.Id) hijo vivo=$(Get-Vivo $hijos[0].ProcessId) visible(handle)=$($p.MainWindowHandle)"
$tokenSesion = [regex]::Match((Invoke-WebRequest -UseBasicParsing "http://127.0.0.1:$puerto/").Content, 'window\.__TOKEN = "([0-9a-f]+)"').Groups[1].Value
$s = Invoke-WebRequest -UseBasicParsing -Method Post -Headers @{ Host = "127.0.0.1:$puerto"; 'X-Coadd-Token' = $tokenSesion } "http://127.0.0.1:$puerto/api/salir"
"A7 POST /api/salir: $($s.StatusCode)"
$fin = (Get-Date).AddSeconds(10)
while ((Get-Date) -lt $fin -and ((Get-Vivo $p.Id) -or (Get-Vivo $hijos[0].ProcessId))) { Start-Sleep -Milliseconds 200 }
"A8 tras Salir ($([int]((Get-Date) - $t0).TotalSeconds) s desde el inicio): escritorio vivo=$(Get-Vivo $p.Id) hijo vivo=$(Get-Vivo $hijos[0].ProcessId)"

# ---------- B ----------
$p = Start-Escritorio 'D:\dev\tmp\esc-prueba-b'
$puerto = Get-Puerto 25
if ($puerto -eq 0) { Stop-Process -Id $p.Id -Force; throw 'B: el hijo no respondio' }
$hijos = @(Get-Hijos $p.Id)
$h = $hijos[0].ProcessId
"B1 arranque: puerto=$puerto hijo=$h"
$sw = [Diagnostics.Stopwatch]::StartNew()
Stop-Process -Id $p.Id -Force
while ($sw.Elapsed.TotalSeconds -lt 10 -and (Get-Vivo $h)) { Start-Sleep -Milliseconds 20 }
"B2 tras Stop-Process -Force: hijo vivo=$(Get-Vivo $h), tardo $([int]$sw.Elapsed.TotalMilliseconds) ms"
$restos = @(Get-Process dei, dei-escritorio -ErrorAction SilentlyContinue | Where-Object { $_.Id -in @($p.Id, $h) })
"B3 procesos nuestros que quedan: $($restos.Count)"
