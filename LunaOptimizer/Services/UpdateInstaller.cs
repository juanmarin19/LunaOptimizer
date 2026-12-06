using System.Diagnostics;
using System.IO;
using System.Text;

namespace LunaOptimizer.Services;

/// <summary>
/// Instala una actualizacion sin sobrescribir el exe en uso:
///   1) copia el nuevo exe junto al actual (misma unidad, reemplazo atomico)
///   2) lanza PowerShell que espera a que la app cierre
///   3) mueve el actual a .old, pone el nuevo y arranca
///   4) si a los 8 s no hay proceso, restaura el .old y arranca la version anterior
///   5) si arranco bien, borra el .old
/// El script va en -EncodedCommand (Base64 UTF-16LE): sin problemas de comillas,
/// acentos ni rutas con espacios.
/// </summary>
public static class UpdateInstaller
{
    public static bool Instalar(string nuevoExe, out string error)
    {
        error = "";
        try
        {
            string actual = Environment.ProcessPath ?? "";
            if (string.IsNullOrEmpty(actual) || !File.Exists(actual))
            {
                error = "No se pudo determinar el ejecutable actual.";
                return false;
            }
            if (!File.Exists(nuevoExe))
            {
                error = "No se encontro la actualizacion descargada.";
                return false;
            }

            string carpeta = Path.GetDirectoryName(actual)!;
            string nuevoLocal = Path.Combine(carpeta, "LunaOptimizer.new.exe");

            // Misma carpeta => Move-Item es un rename, no una copia entre discos.
            File.Copy(nuevoExe, nuevoLocal, overwrite: true);

            string ps = Script(actual, nuevoLocal, Environment.ProcessId);
            string b64 = Convert.ToBase64String(Encoding.Unicode.GetBytes(ps));
            var psi = new ProcessStartInfo("powershell.exe",
                "-NoProfile -NonInteractive -ExecutionPolicy Bypass -WindowStyle Hidden -EncodedCommand " + b64)
            {
                UseShellExecute = false,
                CreateNoWindow = true,
            };
            using var p = Process.Start(psi);
            return p is not null;
        }
        catch (Exception ex)
        {
            error = ex.Message;
            return false;
        }
    }

    private static string Script(string exe, string nuevo, int pid)
    {
        static string Q(string s) => s.Replace("'", "''");
        return $@"
$ErrorActionPreference = 'Stop'
$exe = '{Q(exe)}'
$new = '{Q(nuevo)}'
$old = $exe + '.old'

# esperar a que la instancia actual termine (maximo 30 s)
$limite = (Get-Date).AddSeconds(30)
while ((Get-Process -Id {pid} -ErrorAction SilentlyContinue) -and ((Get-Date) -lt $limite)) {{
    Start-Sleep -Milliseconds 250
}}
Start-Sleep -Milliseconds 400

try {{
    if (Test-Path -LiteralPath $old) {{ Remove-Item -LiteralPath $old -Force }}
    Move-Item -LiteralPath $exe -Destination $old
    Move-Item -LiteralPath $new -Destination $exe
}} catch {{
    # si algo fallo a mitad, dejar la version anterior en su lugar
    if ((Test-Path -LiteralPath $old) -and -not (Test-Path -LiteralPath $exe)) {{
        Move-Item -LiteralPath $old -Destination $exe -Force -ErrorAction SilentlyContinue
    }}
    exit 1
}}

$arrancado = $false
try {{ Start-Process -FilePath $exe; $arrancado = $true }} catch {{ $arrancado = $false }}
$vivo = $false
if ($arrancado) {{
    Start-Sleep -Seconds 8
    $vivo = @(Get-Process -Name 'LunaOptimizer' -ErrorAction SilentlyContinue).Count -gt 0
}}
if ($vivo) {{
    Remove-Item -LiteralPath $old -Force -ErrorAction SilentlyContinue
}} else {{
    # no arranco: volver a la version anterior
    Move-Item -LiteralPath $old -Destination $exe -Force -ErrorAction SilentlyContinue
    Start-Process -FilePath $exe
}}
";
    }
}
