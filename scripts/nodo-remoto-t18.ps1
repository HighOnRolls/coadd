# T1.8: lanza un `dei nodo` en MELINA dentro de una sesion SSH propia y abierta (por el cable) y escribe en
# <Salida>\<Nombre>.dir la multiaddr completa por la que se lo alcanza. El stderr del nodo queda en MELINA (<Nombre>.err).
#   -Accion lanzar : arranca el nodo.   -Accion matar : mata todos los dei.exe de MELINA.   -Accion estado : lista procesos dei/llama.
param(
    [ValidateSet('lanzar', 'matar', 'estado')][string]$Accion = 'lanzar',
    [string]$Nombre = 'nodo-api',
    [int]$Puerto = 47001,
    [int]$Hilos = 6,
    [string]$Ip = '169.254.12.28',
    [string]$Salida = 'D:\dev\dei\docs\reportes\T1.8-crudos',
    [string]$Llave = 'C:\Users\Mateo\.ssh\dei_melina'
)
$ErrorActionPreference = 'Stop'
$Remoto = 'C:\Users\dei\dei-nodo'
$SshBase = @('-i', $Llave, '-o', 'BatchMode=yes', '-o', 'StrictHostKeyChecking=accept-new')
$Utf8 = New-Object Text.UTF8Encoding($false)
function Remoto([string]$texto) {
    $f = Join-Path $env:TEMP 'dei-t18-remoto.ps1'; $o = Join-Path $env:TEMP 'dei-t18-remoto.out'
    [IO.File]::WriteAllText($f, $texto, $Utf8)
    Start-Process -FilePath ssh.exe -ArgumentList ($SshBase + @("dei@$Ip", 'powershell -NoProfile -Command -')) `
        -RedirectStandardInput $f -RedirectStandardOutput $o -RedirectStandardError "$o.err" -Wait -NoNewWindow
    return [IO.File]::ReadAllText($o)
}
if ($Accion -eq 'estado') { Remoto 'Get-Process dei,llama* -ErrorAction SilentlyContinue | Select-Object Name,Id | Format-Table | Out-String'; return }
if ($Accion -eq 'matar') { [void](Remoto 'Get-Process dei -ErrorAction SilentlyContinue | Stop-Process -Force'); return }
$err = "$Remoto\$Nombre.err"
[void](Remoto "Remove-Item '$err' -ErrorAction SilentlyContinue")
$guion = Join-Path $env:TEMP "dei-t18-$Nombre.ps1"
[IO.File]::WriteAllText($guion, "Start-Process -FilePath '$Remoto\dei.exe' -ArgumentList @('nodo','--escuchar','/ip4/0.0.0.0/tcp/$Puerto','--clave','$Remoto\$Nombre.key','--hilos','$Hilos','--mmap') -RedirectStandardOutput '$Remoto\$Nombre.out' -RedirectStandardError '$err' -Wait -NoNewWindow`n", $Utf8)
$null = Start-Process -FilePath ssh.exe -ArgumentList ($SshBase + @("dei@$Ip", 'powershell -NoProfile -Command -')) `
    -RedirectStandardInput $guion -RedirectStandardOutput (Join-Path $Salida "ssh-$Nombre.out") -RedirectStandardError (Join-Path $Salida "ssh-$Nombre.err") -PassThru -WindowStyle Hidden
$id = $null
for ($i = 0; $i -lt 40 -and -not $id; $i++) {
    Start-Sleep -Seconds 1
    $t = Remoto "if (Test-Path '$err') { Get-Content '$err' -Raw }"
    if ($t -match '/p2p/(\S{40,})') { $id = $Matches[1] }
}
if (-not $id) { throw "el nodo $Nombre no dijo donde escucha" }
$dir = "/ip4/$Ip/tcp/$Puerto/p2p/$id"
[IO.File]::WriteAllText((Join-Path $Salida "$Nombre.dir"), $dir, $Utf8)
$dir
