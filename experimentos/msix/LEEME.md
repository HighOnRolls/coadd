# T4.0: DEI como MSIX (prueba de concepto)

Solo prueba el contenedor MSIX (sin Tauri). Estado: el paquete se arma y valida con `makeappx`, pero **no se pudo instalar sin
permisos de administrador** (ver "Bloqueo").

## Armar el paquete

```
powershell -NoProfile -ExecutionPolicy Bypass -File experimentos\msix\armar-msix.ps1 -Empaquetar
```

Usa `dei.exe` y `dei-app.exe` de `D:\dev\cargo-target-par\debug` y deja la carpeta desempaquetada en `D:\dev\tmp\msix-t40\paquete`
y el `.msix` sin firmar en `D:\dev\tmp\msix-t40\dei-t40.msix`. Nada de esto va al repo.

## Bloqueo (requiere administrador, lo decide el usuario)

`Add-AppxPackage -Register` sobre la carpeta falla con `0x80073CFF` (hace falta licencia de desarrollador / carga de prueba).
Evidencia: `docs/reportes/T4.0-crudos/register-intento1.txt`. Una de dos, **como administrador**:

1. Modo desarrollador (la carpeta desempaquetada se registra sin firmar):
   ```
   reg add HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\AppModelUnlock /t REG_DWORD /f /v AllowDevelopmentWithoutDevLicense /d 1
   ```
   (o Configuracion > Para programadores > Modo de programador). Para revertir: mismo comando con `/d 0`.
2. Certificado de prueba (firmar el `.msix` y confiar en el certificado en `TrustedPeople`):
   ```
   $c = New-SelfSignedCertificate -Type Custom -Subject "CN=DEI Prueba T4.0" -KeyUsage DigitalSignature -FriendlyName "DEI prueba T4.0" -CertStoreLocation Cert:\CurrentUser\My -TextExtension @("2.5.29.37={text}1.3.6.1.5.5.7.3.3","2.5.29.19={text}")
   Export-Certificate -Cert $c -FilePath D:\dev\tmp\dei-t40.cer
   Import-Certificate -FilePath D:\dev\tmp\dei-t40.cer -CertStoreLocation Cert:\LocalMachine\TrustedPeople   # administrador
   & "C:\Program Files (x86)\Windows Kits\10\bin\10.0.26100.0\x64\signtool.exe" sign /fd SHA256 /sha1 $c.Thumbprint D:\dev\tmp\msix-t40\dei-t40.msix
   Add-AppxPackage D:\dev\tmp\msix-t40\dei-t40.msix
   ```
   Para revertir: `Remove-Item Cert:\LocalMachine\TrustedPeople\<huella>` (administrador).

Una vez habilitado:

```
Add-AppxPackage -Register D:\dev\tmp\msix-t40\paquete\AppxManifest.xml     # instalar
explorer.exe shell:AppsFolder\DEI.PruebaT40_rvcztyn1rzf9c!DeiApp           # lanzar (o Start-Process con el alias)
Get-AppxPackage DEI.PruebaT40 | Remove-AppxPackage                           # quitar (no pide administrador)
```

Puertos de la prueba: 4171/4172 (anfitrion propio con `scripts/puerta3/arrancar-anfitrion.ps1 -PuertoRelay 4171 -PuertoApi 4172`) y
8150-8159 (`dei-app --puerto 8150`). Carpeta de datos virtualizada esperada: `%LOCALAPPDATA%\Packages\DEI.PruebaT40_rvcztyn1rzf9c\LocalCache\Local\DEI`
(en C:, que tiene ~6 GB libres: medir y borrar al terminar).

## T4.0b (7/12/2026)

Con el modo de programador activo (solo AllowDevelopmentWithoutDevLicense=1) el paquete se registra y se quita, pero el .exe no arranca. Ver docs/reportes/T4.0b.md. rmar-msix.ps1 -Paquete A|B arma cada variante; estado-paquete.ps1 saca la foto de disco y firewall.
