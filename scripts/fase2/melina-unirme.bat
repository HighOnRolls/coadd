@echo off
rem T2.8 - Une a MELINA a la prueba de la fase 2: nodo DEI por el relay de la PC. Doble clic y listo.
rem Lo deja en el escritorio instalar-en-melina.ps1, que reemplaza RELAY_MULTIADDR por el multiaddr del relay.
rem Cierra la ventana (o Ctrl+C) para salir. El log queda en %USERPROFILE%\dei-nodo\fase2\nodo.log
set RELAY=RELAY_MULTIADDR
set CARPETA=C:\Users\dei\dei-nodo\fase2
title DEI - nodo de MELINA (fase 2)
if not exist "%CARPETA%\dei.exe" ( echo Falta %CARPETA%\dei.exe & pause & exit /b 1 )
if "%RELAY%"=="RELAY_MULTIADDR" ( echo Este .bat no esta configurado: falta el relay. & pause & exit /b 1 )
:otra
echo [%date% %time%] arrancando nodo...
"%CARPETA%\dei.exe" nodo --relay %RELAY% --clave "%CARPETA%\melina.key" --mmap --hilos 6 2>> "%CARPETA%\nodo.log"
echo [%date% %time%] el nodo termino (codigo %errorlevel%). Reintento en 5 s; cerra la ventana para salir.
timeout /t 5 >nul
goto otra
