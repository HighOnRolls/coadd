gci C:\Users\dei\dei-nodo\t122 | % { "$($_.Name) $($_.Length)" }
Get-Process | ? { $_.Name -match 'powershell|cmd|llama|dei' } | % { "$($_.Name) $($_.Id)" }
if (Test-Path C:\Users\dei\dei-nodo\t122\corridas.csv) { Get-Content C:\Users\dei\dei-nodo\t122\corridas.csv }
Get-Date -Format o
