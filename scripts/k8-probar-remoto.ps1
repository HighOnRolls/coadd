# K8 punto 4: prueba de punta a punta del JSON remoto firmado, con un servidor HTTP local.
# Firma con la clave real (fuera del repo), sirve el JSON y verifica con `dei app`:
#   1) firma valida  -> /api/remoto avisa la version y /api/catalogo trae el modelo remoto;
#   2) firma rota    -> se ignora y queda anotado en dei-app.log.
# Puertos de la spec K8: servidor HTTP 4185, app 8166. Solo mata los PID que lanza.
# Uso: powershell -NoProfile -ExecutionPolicy Bypass -File scripts\k8-probar-remoto.ps1 [-Dei <dei.exe>] [-Clave <suma-firma.key>]
param(
    [string]$Dei = 'D:\dev\cargo-target-par\release\dei.exe',
    [string]$Clave = 'D:\dev\dei-resultados\claves\suma-firma.key',
    [string]$Salida = 'D:\dev\dei-resultados\k8-prueba'
)
$ErrorActionPreference = 'Stop'
$puertoHttp = 4185
$puertoApp = 8166
if (Test-Path $Salida) { Remove-Item -Recurse -Force $Salida }
$web = Join-Path $Salida 'web'
$datos = Join-Path $Salida 'datos'
New-Item -ItemType Directory -Force $web, $datos | Out-Null

[System.IO.File]::WriteAllText((Join-Path $web 'modelo.gguf'), 'gguf-de-prueba')
[System.IO.File]::WriteAllText((Join-Path $web 'suma.zip'), 'zip-de-prueba')
$shaModelo = (Get-FileHash (Join-Path $web 'modelo.gguf') -Algorithm SHA256).Hash.ToLower()
$shaZip = (Get-FileHash (Join-Path $web 'suma.zip') -Algorithm SHA256).Hash.ToLower()
$base = "http://127.0.0.1:$puertoHttp"
$doc = [ordered]@{
    version = '99.0.0'; url = "$base/suma.zip"; actualizar = $true; notas = 'Prueba K8: version nueva'
    sha256 = $shaZip; bytes = 13
    catalogo = @([ordered]@{ id = 'modelo-remoto'; nombre = 'Modelo remoto de prueba'; url = "$base/modelo.gguf"
        bytes = 14; sha256 = $shaModelo; pcs_16gb = '2'; toks_estimado = '3-4'; nota = 'viene del JSON firmado'; licencia = 'MIT' })
}
$entrada = Join-Path $Salida 'entrada.json'
[System.IO.File]::WriteAllText($entrada, ($doc | ConvertTo-Json -Depth 6))
& $Dei firmar-remoto --clave $Clave --entrada $entrada --salida (Join-Path $web 'ok.json')
if ($LASTEXITCODE -ne 0) { throw 'no se pudo firmar' }
# Roto: mismo JSON firmado con las notas cambiadas.
$roto = (Get-Content (Join-Path $web 'ok.json') -Raw).Replace('Prueba K8: version nueva', 'Notas cambiadas en el camino')
[System.IO.File]::WriteAllText((Join-Path $web 'roto.json'), $roto)
# Sin firma: la entrada tal cual.
Copy-Item $entrada (Join-Path $web 'sin.json')

$http = Start-Process python -ArgumentList '-I', '-m', 'http.server', $puertoHttp, '--bind', '127.0.0.1', '--directory', $web -WindowStyle Hidden -PassThru
$resultado = [ordered]@{}
function Probar-App([string]$archivo, [string]$nombre) {
    $env:COADD_REMOTO_URL = "$base/$archivo"
    $env:DEI_RECEPCIONISTA_RUTA = 'no-se-usa'   # que la app no baje el modelo de la recepcionista
    $app = Start-Process $Dei -ArgumentList 'app', '--puerto', $puertoApp, '--carpeta', $datos, '--sin-navegador' -WindowStyle Hidden -PassThru
    try {
        $api = "http://127.0.0.1:$puertoApp"
        $estado = $null
        for ($i = 0; $i -lt 40; $i++) {
            Start-Sleep -Milliseconds 500
            try {
                $estado = Invoke-RestMethod "$api/api/remoto"
                # la primera revision es inmediata al arrancar; esperar a que deje algo
                if ($estado.hay_version_nueva -or $estado.error) { break }
            } catch { }
        }
        $cat = Invoke-RestMethod "$api/api/catalogo"
        $log = Join-Path $datos 'dei-app.log'
        $ignorado = if (Test-Path $log) { @(Select-String -Path $log -Pattern 'remoto ignorado' | ForEach-Object { $_.Line }) } else { @() }
        $script:resultado[$nombre] = [ordered]@{
            hay_version_nueva = $estado.hay_version_nueva; actualizar = $estado.actualizar
            version_remota = $estado.version_remota; notas = $estado.notas; error = $estado.error
            catalogo_remoto = $estado.catalogo_remoto; log_ignorado = $ignorado; modelos = @($cat | ForEach-Object { $_.id })
        }
    } finally {
        Stop-Process -Id $app.Id -Force
    }
}
try {
    Probar-App 'ok.json' 'firma_valida'
    # Carpeta nueva para que el cache de la corrida buena no tape el resultado.
    Remove-Item -Recurse -Force $datos; New-Item -ItemType Directory $datos | Out-Null
    Probar-App 'roto.json' 'firma_rota'
    Remove-Item -Recurse -Force $datos; New-Item -ItemType Directory $datos | Out-Null
    Probar-App 'sin.json' 'sin_firma'
} finally {
    Stop-Process -Id $http.Id -Force
    Remove-Item Env:\COADD_REMOTO_URL, Env:\DEI_RECEPCIONISTA_RUTA -ErrorAction SilentlyContinue
}
$resultado | ConvertTo-Json -Depth 5 | Tee-Object (Join-Path $Salida 'resultado.json')
