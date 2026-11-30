hostname
(gci C:\Users\dei\dei-nodo\bin).Name
(gci C:\Users\dei\dei-nodo).Name
Get-Process | ? { $_.Name -match 'llama|dei|ping' } | % Name
Get-CimInstance Win32_Processor | % { "$($_.Name) $($_.NumberOfCores)c/$($_.NumberOfLogicalProcessors)t" }
gci C:\Users\dei -Recurse -Depth 3 -Filter *.gguf -ErrorAction SilentlyContinue | % { "$($_.FullName) $($_.Length)" }
Get-Date -Format o
