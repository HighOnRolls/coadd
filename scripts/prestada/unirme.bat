@echo off
rem Une esta PC a DEI como nodo. Doble clic para arrancar. Para cerrar: Ctrl+C o cerrar la ventana.
setlocal EnableExtensions
cd /d "%~dp0"

if not exist "config.txt" (
  echo No encuentro config.txt al lado de este archivo.
  pause
  exit /b 1
)

rem Lee config.txt (clave=valor; las lineas que empiezan con # se ignoran).
for /f "usebackq eol=# tokens=1,* delims==" %%A in ("config.txt") do set "%%A=%%B"

if not defined PUERTO set "PUERTO=7001"
if not defined CARPETA_BLOQUES set "CARPETA_BLOQUES=bloques"
if not defined FLAGS set "FLAGS=--mmap --sin-repack"

if not exist "%CARPETA_BLOQUES%" mkdir "%CARPETA_BLOQUES%"

echo.
echo Direcciones IPv4 de esta PC (la que sirve para la red del celular):
ipconfig | findstr /C:"IPv4"
echo.
echo Arrancando el nodo en el puerto %PUERTO%.
echo Busca la linea "escuchando en" y copia TODO lo que sigue, desde /ip4 hasta el final.
echo Si Windows pregunta por el firewall, marca "Redes privadas" y toca Permitir acceso.
echo.

"%~dp0dei.exe" nodo --escuchar /ip4/0.0.0.0/tcp/%PUERTO% --clave "%~dp0nodo.key" --bloques "%CARPETA_BLOQUES%" %FLAGS%

echo.
echo El nodo se cerro (codigo %ERRORLEVEL%).
pause
