python : Traceback (most recent call last):
En D:\dev\dei-resultados\opus\t117-completar.ps1: 16 Carácter: 1
+ python scripts\resumir-t117.py 2>&1 | Out-File -Encoding utf8 "$D\res ...
+ ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
    + CategoryInfo          : NotSpecified: (Traceback (most recent call last)::String) [], RemoteException
    + FullyQualifiedErrorId : NativeCommandError
 
  File "D:\dev\dei-push\scripts\resumir-t117.py", line 160, in <module>
    main()
  File "D:\dev\dei-push\scripts\resumir-t117.py", line 155, in main
    (RAIZ / "resumen.md").write_text(texto, encoding="utf-8")
  File "C:\Users\Mateo\AppData\Local\Programs\Python\Python312\Lib\pathlib.py", line 1047, in write_text
    with self.open(mode='w', encoding=encoding, errors=errors, newline=newline) as f:
         ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "C:\Users\Mateo\AppData\Local\Programs\Python\Python312\Lib\pathlib.py", line 1013, in open
    return io.open(self, mode, buffering, encoding, errors, newline)
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
PermissionError: [Errno 13] Permission denied: 'D:\\Dev\\dei-push\\docs\\reportes\\T1.17-crudos\\resumen.md'
