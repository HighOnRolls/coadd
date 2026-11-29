# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
#
# Hook PreToolUse (Bash/PowerShell) para ahorrar tokens:
#  - `cargo test ...` simple: lo reescribe para que solo muestre fallos y resumenes.
#  - cat/Get-Content de algo dentro de *-crudos: bloquea (codigo 2).
$entrada = [Console]::In.ReadToEnd() | ConvertFrom-Json
$orden = [string]$entrada.tool_input.command

if ($orden -match '(?i)\b(cat|type|gc|get-content)\b[^|;&]*-crudos') {
    [Console]::Error.WriteLine('Bloqueado: no leas crudos enteros (gastan tokens). Usa el script de resumen de la tarea (scripts/resumir-*.py o scripts/medir-*.ps1) o lee solo la cola con Select-Object -Last 20.')
    exit 2
}

# Solo `cargo test [args]` sin tuberias, encadenados ni redirecciones: lo demas se deja pasar.
if ($orden -match '^\s*cargo test(\s[^|;&<>]*)?$') {
    $nueva = $orden.TrimEnd() + ' 2>&1 | python -I scripts/hooks/filtrar-cargo-test.py'
    $tool = $entrada.tool_input
    $tool.command = $nueva
    $salida = @{ hookSpecificOutput = @{ hookEventName = 'PreToolUse'; permissionDecision = 'allow'; updatedInput = $tool } }
    [Console]::Out.Write(($salida | ConvertTo-Json -Depth 6 -Compress))
}
exit 0
