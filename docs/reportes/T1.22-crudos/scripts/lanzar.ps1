Remove-Item C:\Users\dei\dei-nodo\t122\* -Exclude ram-prueba.csv -Force -ErrorAction SilentlyContinue
schtasks /create /tn t122med /tr "powershell -NoProfile -ExecutionPolicy Bypass -File C:\Users\dei\medir-melina.ps1" /sc once /st 23:59 /f
schtasks /run /tn t122med
Start-Sleep 20
Get-Content C:\Users\dei\dei-nodo\t122\corridas.csv
Get-Process llama-bench | % { "$($_.Id) up" }
