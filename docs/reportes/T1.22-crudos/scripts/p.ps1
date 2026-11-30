schtasks /query /tn t122med /v /fo list | Select-String 'Estado|Último|Ultimo|Resultado|Ejecutar como|Modo de inicio'
gci C:\Users\dei\dei-nodo\t122 | % Name
