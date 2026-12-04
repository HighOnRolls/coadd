$env:TEMP='D:\dev\tmp'
powershell -NoProfile -ExecutionPolicy Bypass -File D:\dev\tmp\medir-t210.ps1 -Modelo gptoss -Configs 'R3,S-MEL' -Salida D:\dev\tmp\t213\gptoss -ShaS720 b70592d96e5f3473b7abfc4bb6f31745145bec6b20475fa7f8d424105e151b8f -ShaM2135 af9a4a9951e19c952e208025c1b5aefcf32a32e49cf24a7a4591711c26e942c8 -Tope '2026-12-04T05:00:00'
powershell -NoProfile -ExecutionPolicy Bypass -File D:\dev\tmp\medir-t210.ps1 -Modelo q6 -Configs 'S-MEL,R-MEL,R3' -Salida D:\dev\tmp\t213\q6 -Tope '2026-12-04T05:00:00'
'FIN' | Set-Content D:\dev\tmp\t213\FIN-TOTAL.txt
