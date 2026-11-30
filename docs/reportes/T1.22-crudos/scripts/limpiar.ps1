Get-Process | ? { $_.Name -match 'llama|^dei$' } | % { "QUEDA $($_.Name)" }
schtasks /query /tn t122med 2>&1 | Out-Null; "tarea exit $LASTEXITCODE"
Remove-Item C:\Users\dei\dei-nodo\t122master,C:\Users\dei\dei-nodo\t122 -Recurse -Force
Remove-Item C:\Users\dei\inv.ps1,C:\Users\dei\helpm.ps1,C:\Users\dei\medir-melina.ps1,C:\Users\dei\lanzar.*,C:\Users\dei\lanzar2.bat,C:\Users\dei\estado.ps1,C:\Users\dei\p.ps1,C:\Users\dei\ver.ps1,C:\Users\dei\dei-nodo\sha.ps1 -ErrorAction SilentlyContinue
"limpio"
