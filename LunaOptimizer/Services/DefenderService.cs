using System.Diagnostics;
using System.Globalization;
using System.Management;
using System.ServiceProcess;
using System.IO;
using System.Text;
using System.Text.Json;

namespace LunaOptimizer.Services;

public class DefenderEstado
{
    public bool Disponible { get; set; }
    public bool Antivirus { get; set; }
    public bool TiempoReal { get; set; }
    public DateTime? Firmas { get; set; }
    public DateTime? UltimoExamen { get; set; }
    public string? Error { get; set; }
    /// <summary>Nombre del antivirus que esta protegiendo (Defender o uno de terceros).</summary>
    public string? Proveedor { get; set; }
    /// <summary>true si la proteccion la da un antivirus de terceros registrado en Windows.</summary>
    public bool Tercero { get; set; }

    public string FirmasTexto => Firmas is null ? "—" : Firmas.Value.ToString("dd/MM/yyyy");
    public string UltimoExamenTexto => UltimoExamen is null ? "Nunca" : UltimoExamen.Value.ToString("dd/MM/yyyy HH:mm");
    public int DiasSinFirmas => Firmas is null ? 999 : (int)(DateTime.Now - Firmas.Value).TotalDays;
}

/// <summary>
/// Antivirus de Windows: estado (proteccion en tiempo real, firmas) y examen
/// rapido. Usa Get-MpComputerStatus y MpCmdRun.exe, las herramientas propias de
/// Defender; si el equipo usa otro antivirus se informa y no se toca nada.
/// </summary>
public static class DefenderService
{
    private static Process? _examen;

    public static async Task<DefenderEstado> GetEstadoAsync(CancellationToken token = default)
    {
        var estado = new DefenderEstado();
        try
        {
            string salida = await RunPowerShellAsync(
                "try { Get-MpComputerStatus | Select-Object AntivirusEnabled,RealTimeProtectionEnabled," +
                "AntivirusSignatureLastUpdated,QuickScanEndTime,FullScanEndTime | ConvertTo-Json -Compress } " +
                "catch { '{}' }", token).ConfigureAwait(false);

            using var doc = JsonDocument.Parse(string.IsNullOrWhiteSpace(salida) ? "{}" : salida);
            var r = doc.RootElement;
            if (r.ValueKind != JsonValueKind.Object || !r.TryGetProperty("AntivirusEnabled", out var av))
            {
                // Puede ser un equipo con antivirus de terceros: Defender apaga su
                // proveedor WMI y Get-MpComputerStatus falla. Se pregunta a Windows
                // (SecurityCenter2) que antivirus esta registrado antes de alarmar.
                AplicarFallback(estado);
                return estado;
            }
            estado.Disponible = true;
            estado.Proveedor = "Windows Defender";
            estado.Antivirus = av.ValueKind == JsonValueKind.True;
            estado.TiempoReal = r.TryGetProperty("RealTimeProtectionEnabled", out var rt) && rt.ValueKind == JsonValueKind.True;
            estado.Firmas = Fecha(r, "AntivirusSignatureLastUpdated");
            estado.UltimoExamen = Fecha(r, "QuickScanEndTime") ?? Fecha(r, "FullScanEndTime");
            if (!estado.Antivirus)
                estado.Error = "Otro antivirus esta activo";
        }
        catch (Exception ex)
        {
            AplicarFallback(estado);
            if (!estado.Disponible) AppLog.Error(ex, "estado de Defender");
        }
        return estado;
    }

    /// <summary>
    /// Defender no responde: se comprueba si hay un antivirus de terceros activo
    /// (SecurityCenter2) y, si no, si el servicio WinDefend esta detenido. Asi no
    /// se muestra un falso error en equipos con Bitdefender/Kaspersky/ESET...
    /// </summary>
    private static void AplicarFallback(DefenderEstado estado)
    {
        var tercero = DetectarTercero();
        if (tercero is not null)
        {
            estado.Disponible = true;
            estado.Tercero = true;
            estado.Proveedor = tercero.Value.nombre;
            estado.Antivirus = tercero.Value.activo;
            estado.TiempoReal = tercero.Value.activo;
            estado.Error = tercero.Value.activo
                ? null
                : $"El antivirus {tercero.Value.nombre} esta desactivado";
            return;
        }

        estado.Error = WinDefendDetenido()
            ? "Windows Defender esta detenido y no hay otro antivirus registrado"
            : "Windows Defender no responde";
    }

    /// <summary>Antivirus registrado en Windows (root\SecurityCenter2).</summary>
    private static (string nombre, bool activo, bool alDia)? DetectarTercero()
    {
        try
        {
            using var buscador = new ManagementObjectSearcher(
                @"root\SecurityCenter2", "SELECT DisplayName, ProductState FROM AntiVirusProduct");
            foreach (var o in buscador.Get())
            {
                using var mo = (ManagementObject)o;
                string nombre = mo["DisplayName"] as string ?? "Antivirus";
                if (nombre.Contains("Windows Defender", StringComparison.OrdinalIgnoreCase)) continue;
                int estado = 0;
                try { estado = Convert.ToInt32(mo["ProductState"] ?? 0); } catch { }
                // ProductState: bit 0x1000 = proteccion activa; 0x10 = firmas vencidas.
                bool activo = (estado & 0x1000) != 0;
                bool alDia = (estado & 0x10) == 0;
                return (nombre, activo, alDia);
            }
        }
        catch { }
        return null;
    }

    private static bool WinDefendDetenido()
    {
        try
        {
            using var sc = new ServiceController("WinDefend");
            return sc.Status != ServiceControllerStatus.Running;
        }
        catch { return false; }
    }

    private static DateTime? Fecha(JsonElement r, string propiedad)
    {
        try
        {
            if (!r.TryGetProperty(propiedad, out var v)) return null;
            if (v.ValueKind == JsonValueKind.String &&
                DateTime.TryParse(v.GetString(), CultureInfo.InvariantCulture,
                    DateTimeStyles.AdjustToUniversal | DateTimeStyles.AssumeUniversal, out var d))
                return d.ToLocalTime();
        }
        catch { }
        return null;
    }

    /// <summary>
    /// Examen rapido. Devuelve el codigo de MpCmdRun (0 = limpio, 2 = amenazas).
    /// Se puede cancelar: se mata el proceso de MpCmdRun.
    /// </summary>
    public static async Task<(int codigo, string salida)> ExamenRapidoAsync(CancellationToken token)
    {
        string? exe = RutaMpCmdRun();
        if (exe is null) return (-1, "No se encontro MpCmdRun.exe (Defender no esta instalado).");

        try
        {
            var psi = new ProcessStartInfo(exe, "-Scan -ScanType 1")
            {
                RedirectStandardOutput = true,
                RedirectStandardError = true,
                UseShellExecute = false,
                CreateNoWindow = true,
            };
            var p = new Process { StartInfo = psi };
            _examen = p;
            if (!p.Start()) return (-1, "No se pudo iniciar el examen.");

            using var reg = token.Register(() => { try { if (!p.HasExited) p.Kill(true); } catch { } });

            var salida = new System.Text.StringBuilder();
            p.OutputDataReceived += (_, e) => { if (e.Data is not null) salida.AppendLine(e.Data); };
            p.ErrorDataReceived += (_, e) => { if (e.Data is not null) salida.AppendLine(e.Data); };
            p.BeginOutputReadLine();
            p.BeginErrorReadLine();

            await p.WaitForExitAsync(token).ConfigureAwait(false);
            return (p.ExitCode, salida.ToString().Trim());
        }
        catch (OperationCanceledException) { return (-2, "Examen cancelado."); }
        catch (Exception ex)
        {
            AppLog.Error(ex, "examen rapido");
            return (-1, "Error: " + ex.Message);
        }
        finally { _examen = null; }
    }

    public static void Cancelar()
    {
        try { if (_examen is { HasExited: false }) _examen.Kill(true); } catch { }
    }

    private static string? RutaMpCmdRun()
    {
        try
        {
            string directo = Path.Combine(
                Environment.GetFolderPath(Environment.SpecialFolder.ProgramFiles),
                "Windows Defender", "MpCmdRun.exe");
            if (File.Exists(directo)) return directo;

            string plataforma = Path.Combine(
                Environment.GetFolderPath(Environment.SpecialFolder.CommonApplicationData),
                "Microsoft", "Windows Defender", "Platform");
            if (Directory.Exists(plataforma))
            {
                var carpeta = Directory.GetDirectories(plataforma)
                    .Select(d => new { Ruta = d, Nombre = Path.GetFileName(d) })
                    .Where(d => Version.TryParse(d.Nombre, out _))
                    .OrderByDescending(d => Version.Parse(d.Nombre))
                    .FirstOrDefault();
                if (carpeta is not null)
                {
                    string exe = Path.Combine(carpeta.Ruta, "MpCmdRun.exe");
                    if (File.Exists(exe)) return exe;
                }
            }
        }
        catch { }
        return null;
    }

    public static async Task<string> RunPowerShellAsync(string comando, CancellationToken token, int timeoutMs = 20000)
    {
        // -EncodedCommand (Base64 UTF-16LE): evita el infierno de comillas de
        // -Command, donde un " dentro del script rompia la linea de comandos.
        string b64 = Convert.ToBase64String(Encoding.Unicode.GetBytes(comando));
        var psi = new ProcessStartInfo("powershell.exe",
            "-NoProfile -NonInteractive -ExecutionPolicy Bypass -EncodedCommand " + b64)
        {
            RedirectStandardOutput = true,
            RedirectStandardError = true,
            UseShellExecute = false,
            CreateNoWindow = true,
        };

        using var p = new Process { StartInfo = psi };
        if (!p.Start()) return "";

        // Los DOS flujos se leen a la vez: si solo se lee stdout, un stderr
        // lleno (4 KB) bloquea al hijo escribiendo y el padre espera para
        // siempre. Y se leen con el token del timeout, no con el del llamador,
        // para que CancelAfter realmente corte.
        using var cts = new CancellationTokenSource(timeoutMs);
        using var linked = CancellationTokenSource.CreateLinkedTokenSource(token, cts.Token);
        Task<string> salidaTask = p.StandardOutput.ReadToEndAsync(linked.Token);
        Task<string> errorTask = p.StandardError.ReadToEndAsync(linked.Token);

        try
        {
            await p.WaitForExitAsync(linked.Token).ConfigureAwait(false);
            string salida = await salidaTask.ConfigureAwait(false);
            // drenar stderr: WaitForExitAsync no garantiza que los readers terminaron
            try { await errorTask.ConfigureAwait(false); } catch { }
            return salida.Trim();
        }
        catch (OperationCanceledException)
        {
            try { if (!p.HasExited) p.Kill(entireProcessTree: true); } catch { }
            AppLog.Error(new System.TimeoutException($"PowerShell no termino en {timeoutMs} ms"), "powershell");
            return "";
        }
        catch (Exception ex)
        {
            try { if (!p.HasExited) p.Kill(entireProcessTree: true); } catch { }
            AppLog.Error(ex, "powershell");
            return "";
        }
    }
}
