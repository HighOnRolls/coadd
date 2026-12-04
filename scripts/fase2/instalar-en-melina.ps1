# T2.8 - Instala el kit en MELINA. Lo corre Opus el viernes a la noche (por SSH o en MELINA); el sabado nadie toca MELINA.
# Hace: copia dei.exe (el de main) y el .bat al escritorio, y corta q6-18-35 desde el Q6 completo que ya esta en MELINA.
# Uso (EN MELINA): powershell -File instalar-en-melina.ps1 -Relay <multiaddr con /p2p/..> -DeiExe <ruta al dei.exe> [-Escritorio <ruta>]
# Verifica sha256 de lo copiado contra -ShaDei si se da, y deja sha256 de q6-18-35 en la carpeta (completar-plan.ps1 lo usa).
param(
    [Parameter(Mandatory = $true)][string]$Relay,
    [string]$DeiExe = '',
    [string]$ShaDei = '',
    [string]$Escritorio = [Environment]::GetFolderPath('Desktop'),
    [switch]$SoloBat  # T2.14: solo genera el .bat (para probarlo sin tocar dei.exe ni los bloques)
)
$ErrorActionPreference = 'Stop'
# El repo guarda LF (.gitattributes); cmd.exe necesita CRLF (con LF los goto/etiquetas fallan).
# Solo se reemplaza la asignacion `set RELAY=`: el control `if "%RELAY%"==""` no lleva el marcador.
$bat = ((Get-Content (Join-Path $PSScriptRoot 'melina-unirme.bat') -Raw).Replace('RELAY_MULTIADDR', $Relay) -replace "`r?`n", "`r`n")
[IO.File]::WriteAllText("$Escritorio\DEI-unirme.bat", $bat, (New-Object Text.ASCIIEncoding))
# T2.16: el log va a C:\DEI (la sesion de MELINA no es la del usuario dei y no puede escribir en su carpeta).
New-Item -ItemType Directory -Force 'C:\DEI' | Out-Null
& icacls 'C:\DEI' /grant '*S-1-5-11:(OI)(CI)M' | Out-Null  # Usuarios autenticados: modificar
if ($LASTEXITCODE -ne 0) { throw 'no se pudo dar permiso de escritura en C:\DEI' }
if ($SoloBat) { return }
if (-not $DeiExe) { throw 'falta -DeiExe' }
$car = 'C:\Users\dei\dei-nodo\fase2'
$q6 = 'C:\Users\dei\dei-nodo\Qwen3-30B-A3B-Q6_K.gguf'
$bloque = "$car\q6-18-35.gguf"
New-Item -ItemType Directory -Force $car | Out-Null
if (-not (Test-Path $q6)) { throw "falta $q6" }
Copy-Item $DeiExe "$car\dei.exe" -Force
$sha = (Get-FileHash "$car\dei.exe" -Algorithm SHA256).Hash.ToLower()
if ($ShaDei -and $sha -ne $ShaDei.ToLower()) { throw "sha256 de dei.exe no coincide: $sha" }
if (-not (Test-Path "$car\q6-18-35.listo")) {
    Remove-Item $bloque -ErrorAction SilentlyContinue
    & "$car\dei.exe" bloque cortar --modelo $q6 --desde 18 --hasta 35 --salida $bloque
    if ($LASTEXITCODE -ne 0) { throw 'bloque cortar fallo' }
    Set-Content "$car\q6-18-35.listo" 'ok'
}
# Archivo de 12 GB: Get-FileHash lee todo (unos minutos en MELINA).
$shaB = (Get-FileHash $bloque -Algorithm SHA256).Hash.ToLower()
Set-Content "$car\sha256.txt" @("$sha  dei.exe", "$shaB  q6-18-35.gguf")
Get-Content "$car\sha256.txt"
# PeerId de la clave fija de MELINA (se crea la clave; el nodo escucha en local unos segundos y se corta).
$pr = Start-Process "$car\dei.exe" -ArgumentList "nodo --escuchar /ip4/127.0.0.1/tcp/0 --clave `"$car\melina.key`"" -RedirectStandardError "$car\peer.err" -RedirectStandardOutput "$car\peer.out" -PassThru -WindowStyle Hidden
Start-Sleep -Seconds 6
Stop-Process -Id $pr.Id -Force -ErrorAction SilentlyContinue
$peer = (Select-String -Path "$car\peer.err" -Pattern '/p2p/([A-Za-z0-9]+)' | Select-Object -First 1).Matches[0].Groups[1].Value
if (-not $peer) { throw 'no pude leer el PeerId de MELINA' }
Set-Content "$car\peer_id.txt" $peer
Write-Output "PeerId de MELINA: $peer"
Write-Output "Escritorio: $Escritorio\DEI-unirme.bat  (el usuario hace doble clic el sabado)"
