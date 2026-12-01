@echo off
rem Cambia dei.exe por la version nueva de la PC principal. Cerra antes unirme.bat.
setlocal EnableExtensions
cd /d "%~dp0"

if not exist "config.txt" (
  echo No encuentro config.txt al lado de este archivo.
  pause
  exit /b 1
)
for /f "usebackq eol=# tokens=1,* delims==" %%A in ("config.txt") do set "%%A=%%B"

set "NUEVO=%CARPETA_COMPARTIDA%\dei.exe"
if not exist "%NUEVO%" (
  echo No encuentro "%NUEVO%".
  echo Revisa CARPETA_COMPARTIDA en config.txt y que la PC principal este encendida.
  pause
  exit /b 1
)

echo Esto reemplaza dei.exe por la version nueva. La anterior queda como dei-anterior.exe.
echo Asegurate de haber cerrado la ventana de unirme.bat.
pause

if exist "dei-anterior.exe" del "dei-anterior.exe"
if exist "dei.exe" move /Y "dei.exe" "dei-anterior.exe" >nul
copy /Y "%NUEVO%" "dei.exe" >nul
if errorlevel 1 (
  echo Fallo la copia. Vuelvo a dejar la version anterior.
  if exist "dei-anterior.exe" move /Y "dei-anterior.exe" "dei.exe" >nul
  pause
  exit /b 1
)

echo Listo. Ahora abri unirme.bat de nuevo.
pause
