# T2.8 - (PC) Arma el .tar.gz del repo, lo sube al servidor por scp junto con los scripts, y corre servidor-preparar.sh.
# Uso: powershell -ExecutionPolicy Bypass -File scripts\fase2\subir-al-servidor.ps1 -Servidor root@1.2.3.4 -Clave C:\Users\Mateo\.ssh\dei_hetzner [-Ref HEAD] [-SinPreparar]
# El tar.gz sale de `git archive <Ref>`: solo lo commiteado, sin target/ ni modelos (que no estan en git).
param(
    [Parameter(Mandatory = $true)][string]$Servidor,
    [Parameter(Mandatory = $true)][string]$Clave,
    [string]$Ref = 'HEAD',
    [switch]$SinPreparar
)
$ErrorActionPreference = 'Stop'
$repo = Split-Path (Split-Path $PSScriptRoot)
$tmp = if ($env:TEMP) { $env:TEMP } else { 'D:\dev\tmp' }
$tar = Join-Path $tmp 'dei-repo.tar.gz'
$opt = @('-i', $Clave, '-o', 'ConnectTimeout=15', '-o', 'ServerAliveInterval=15')

Push-Location $repo
try { & git archive --format=tar.gz -o $tar $Ref; if ($LASTEXITCODE -ne 0) { throw "git archive fallo" } } finally { Pop-Location }
$mb = [math]::Round((Get-Item $tar).Length / 1MB, 1)
Write-Output "tar.gz: $tar ($mb MB, sha256 $((Get-FileHash $tar -Algorithm SHA256).Hash.ToLower()))"

& ssh @opt $Servidor 'mkdir -p ~/dei-fase2'
if ($LASTEXITCODE -ne 0) { throw "ssh fallo (clave, IP o usuario)" }
& scp @opt $tar "${Servidor}:dei-fase2/dei-repo.tar.gz"
if ($LASTEXITCODE -ne 0) { throw "scp del tar.gz fallo" }
foreach ($s in 'servidor-preparar.sh', 'servidor-nodo.sh', 'servidor-parar.sh') {
    # Se normaliza CRLF -> LF por si el archivo se editó en Windows.
    $txt = (Get-Content (Join-Path $PSScriptRoot $s) -Raw) -replace "`r`n", "`n"
    $loc = Join-Path $tmp $s
    [IO.File]::WriteAllText($loc, $txt, (New-Object Text.UTF8Encoding($false)))
    & scp @opt $loc "${Servidor}:dei-fase2/$s"
    if ($LASTEXITCODE -ne 0) { throw "scp de $s fallo" }
}
& ssh @opt $Servidor 'chmod +x ~/dei-fase2/*.sh'
if ($SinPreparar) { Write-Output 'subido; sin preparar (-SinPreparar)'; exit 0 }
# Idempotente y la descarga reanuda: si la sesion se corta, se vuelve a correr este mismo comando.
& ssh @opt $Servidor 'bash ~/dei-fase2/servidor-preparar.sh 2>&1 | tee ~/dei-fase2/preparar.log'
if ($LASTEXITCODE -ne 0) { throw "servidor-preparar.sh fallo (log en ~/dei-fase2/preparar.log)" }
