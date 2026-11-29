@echo off
rem Tarde 29/11 (Opus): espera la descarga de Qwen3.6, barrido T1.7 (solo), copia Qwen3.6 + InferSSD a MELINA, mide S1.
set K=C:\Users\Mateo\.ssh\dei_melina
set H=dei@169.254.12.28
set L=D:\dev\dei-resultados\opus\tarde-29.log
set F=D:\dev\modelos\Qwen3.6-35B-A3B-Q4_K_M.gguf
echo inicio %date% %time% > %L%
:espera
findstr /c:"FIN " D:\dev\modelos\descarga-qwen36.log >nul || (timeout /t 60 /nobreak >nul & goto espera)
findstr /i "f4ffe03c9139e6a905a5d346f77d9fabdd179367c3280dfd005d1e75ca5ed8c8" D:\dev\modelos\descarga-qwen36.log | findstr /v esperado >nul || (echo SHA DISTINTO, corto >> %L% & goto :eof)
echo descarga ok %time% >> %L%
cd /d D:\dev\dei
powershell -NoProfile -ExecutionPolicy Bypass -File D:\dev\dei\scripts\sesion-t17.ps1 >> %L% 2>&1
echo fin T1.7 %errorlevel% %time% >> %L%
scp -q -i %K% %F% %H%:dei-nodo/Qwen3.6-35B-A3B-Q4_K_M.gguf >> %L% 2>&1
ssh -i %K% %H% "certutil -hashfile C:\Users\dei\dei-nodo\Qwen3.6-35B-A3B-Q4_K_M.gguf SHA256" >> %L% 2>&1
ssh -i %K% %H% "New-Item -ItemType Directory -Force C:\Users\dei\dei-nodo\inferssd | Out-Null" >> %L% 2>&1
scp -q -i %K% D:\dev\inferssd\build\bin\Release\*.exe D:\dev\inferssd\build\bin\Release\*.dll %H%:dei-nodo/inferssd/ >> %L% 2>&1
scp -q -i %K% D:\dev\dei-resultados\opus\s1-melina.ps1 %H%:dei-nodo/s1-melina.ps1 >> %L% 2>&1
echo copias %errorlevel% %time% >> %L%
ssh -i %K% %H% powershell -NoProfile -ExecutionPolicy Bypass -File C:\Users\dei\dei-nodo\s1-melina.ps1 >> %L% 2>&1
echo FIN %date% %time% >> %L%
