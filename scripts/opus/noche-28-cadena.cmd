@echo off
rem Noche 28/11 (Opus): 1) sondeo de especulacion en MELINA  2) bloques de Q6 para la puerta 1 del domingo.
set K=C:\Users\Mateo\.ssh\dei_melina
set H=dei@169.254.12.28
set L=D:\dev\dei-resultados\opus\noche-28.log
set B=D:\dev\modelos\bloques
echo inicio %date% %time% > %L%
ssh -i %K% %H% "if not exist C:\Users\dei\dei-nodo\srv mkdir C:\Users\dei\dei-nodo\srv" >> %L% 2>&1
scp -q -i %K% D:\dev\llama-rpc\build-server\bin\Release\*.exe D:\dev\llama-rpc\build-server\bin\Release\*.dll %H%:dei-nodo/srv/ >> %L% 2>&1
scp -q -i %K% D:\dev\modelos\Qwen3-0.6B-Q8_0.gguf D:\dev\dei-resultados\opus\t20s-melina.ps1 %H%:dei-nodo/ >> %L% 2>&1
echo copia chica %errorlevel% %time% >> %L%
ssh -i %K% %H% powershell -NoProfile -ExecutionPolicy Bypass -File C:\Users\dei\dei-nodo\t20s-melina.ps1 >> %L% 2>&1
echo fin sondeo %errorlevel% %time% >> %L%
D:\dev\cargo-target\release\dei.exe bloque cortar --modelo D:\dev\modelos\Qwen3-30B-A3B-Q6_K.gguf --desde 0 --hasta 17 --sin-cabeza --salida %B%\qwen6-0-17-sc.gguf >> %L% 2>&1
echo corte1 %errorlevel% %time% >> %L%
D:\dev\cargo-target\release\dei.exe bloque cortar --modelo D:\dev\modelos\Qwen3-30B-A3B-Q6_K.gguf --desde 18 --hasta 47 --salida %B%\qwen6-18-47.gguf >> %L% 2>&1
echo corte2 %errorlevel% %time% >> %L%
certutil -hashfile %B%\qwen6-0-17-sc.gguf SHA256 >> %L% 2>&1
certutil -hashfile %B%\qwen6-18-47.gguf SHA256 >> %L% 2>&1
scp -q -i %K% %B%\qwen6-18-47.gguf %H%:dei-nodo/qwen6-18-47.gguf >> %L% 2>&1
echo copia bloque %errorlevel% %time% >> %L%
ssh -i %K% %H% "certutil -hashfile C:\Users\dei\dei-nodo\qwen6-18-47.gguf SHA256" >> %L% 2>&1
echo FIN %date% %time% >> %L%
