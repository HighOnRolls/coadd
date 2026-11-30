Get-Content C:\Users\dei\dei-nodo\w.ps1 -TotalCount 15
'-----'
Get-Content C:\Users\dei\dei-nodo\t.ps1 -TotalCount 15
'-----'
Get-Content C:\Users\dei\dei-nodo\c.ps1 -TotalCount 10
'-----'
Select-String -Path C:\Users\dei\dei-nodo\t120-melina.ps1 -Pattern 'cmd|Start-Process|start ' | % Line
'-----'
Select-String -Path C:\Users\dei\dei-nodo\bin\*.ps1,C:\Users\dei\dei-nodo\*.ps1 -Pattern 'cmd /c|schtasks' | select -First 8 | % { "$($_.Filename): $($_.Line)" }
