using System.Diagnostics;
using System.IO;
using System.Net.Http;
using System.Security.Cryptography;
using System.Text.Json;

namespace LunaOptimizer.Services;

public sealed class UpdateInfo
{
    public string Tag { get; set; } = "";
    public Version Version { get; set; } = new(0, 0);
    public string Notas { get; set; } = "";
    public string UrlExe { get; set; } = "";
    public string UrlSha { get; set; } = "";
    public long Tamano { get; set; }
    public bool EsBeta { get; set; }
    public string Pagina { get; set; } = "";
}

/// <summary>
/// Busca, descarga y verifica actualizaciones desde GitHub Releases.
/// Estable = ultimo release publicado; Beta = tambien prereleases.
/// La verificacion es HTTPS + SHA-256 publicado como asset (no hay firma
/// Authenticode todavia: la UI lo dice y no promete identidad del autor).
/// </summary>
public static class UpdateService
{
    private const string Repo = "juanmarin19/LunaOptimizer";
    private static readonly HttpClient Http = CrearCliente();

    private static HttpClient CrearCliente()
    {
        var h = new HttpClient { Timeout = TimeSpan.FromSeconds(30) };
        h.DefaultRequestHeaders.UserAgent.ParseAdd("LunaOptimizer/" + VersionActual());
        h.DefaultRequestHeaders.Accept.ParseAdd("application/vnd.github+json");
        return h;
    }

    /// <summary>Se dispara cuando una busqueda encuentra una version nueva.</summary>
    public static event Action<UpdateInfo?>? Detectada;

    public static Version VersionActual() =>
        System.Reflection.Assembly.GetExecutingAssembly().GetName().Version ?? new Version(1, 0);

    /// <summary>Devuelve la version mas nueva que la instalada, o null si esta al dia.</summary>
    public static async Task<UpdateInfo?> BuscarAsync(bool incluirBeta, CancellationToken token = default, Version? versionActual = null)
    {
        try
        {
            string url = $"https://api.github.com/repos/{Repo}/releases?per_page=20";
            using var resp = await Http.GetAsync(url, token).ConfigureAwait(false);
            if (!resp.IsSuccessStatusCode)
            {
                AppLog.Error(new HttpRequestException($"GitHub respondio {(int)resp.StatusCode}"), "buscar actualizaciones");
                return null;
            }

            using var doc = JsonDocument.Parse(await resp.Content.ReadAsStringAsync(token).ConfigureAwait(false));
            UpdateInfo? mejor = null;
            foreach (var r in doc.RootElement.EnumerateArray())
            {
                if (r.TryGetProperty("draft", out var d) && d.ValueKind == JsonValueKind.True) continue;
                bool pre = r.TryGetProperty("prerelease", out var p) && p.ValueKind == JsonValueKind.True;
                if (pre && !incluirBeta) continue;

                var info = Leer(r, pre);
                if (info is null) continue;
                if (mejor is null || info.Version > mejor.Version) mejor = info;
            }

            var actual = versionActual ?? VersionActual();
            var hay = mejor is not null && mejor.Version > actual ? mejor : null;
            Detectada?.Invoke(hay);
            return hay;
        }
        catch (OperationCanceledException) { return null; }
        catch (Exception ex) { AppLog.Error(ex, "buscar actualizaciones"); return null; }
    }

    private static UpdateInfo? Leer(JsonElement r, bool beta)
    {
        try
        {
            string tag = r.GetProperty("tag_name").GetString() ?? "";
            var version = Parsear(tag);
            if (version is null) return null;

            var info = new UpdateInfo
            {
                Tag = tag,
                Version = version,
                EsBeta = beta,
                Notas = r.TryGetProperty("body", out var b) ? (b.GetString() ?? "") : "",
                Pagina = r.TryGetProperty("html_url", out var h) ? (h.GetString() ?? "") : "",
            };

            if (r.TryGetProperty("assets", out var assets) && assets.ValueKind == JsonValueKind.Array)
            {
                foreach (var a in assets.EnumerateArray())
                {
                    string nombre = a.TryGetProperty("name", out var n) ? (n.GetString() ?? "") : "";
                    string url = a.TryGetProperty("browser_download_url", out var u) ? (u.GetString() ?? "") : "";
                    long tam = a.TryGetProperty("size", out var s) && s.TryGetInt64(out var v) ? v : 0;
                    if (nombre.Equals("LunaOptimizer.exe", StringComparison.OrdinalIgnoreCase))
                    {
                        info.UrlExe = url;
                        info.Tamano = tam;
                    }
                    else if (nombre.EndsWith(".sha256", StringComparison.OrdinalIgnoreCase))
                    {
                        info.UrlSha = url;
                    }
                }
            }

            // Sin exe no hay actualizacion instalable.
            return string.IsNullOrEmpty(info.UrlExe) ? null : info;
        }
        catch { return null; }
    }

    /// <summary>"V2.6.1" / "v2.6.1-beta" / "2.6.1" -> Version</summary>
    public static Version? Parsear(string tag)
    {
        try
        {
            var s = tag.Trim().TrimStart('v', 'V');
            // cortar sufijos tipo "-beta.2"
            int guion = s.IndexOfAny(new[] { '-', '+' });
            if (guion > 0) s = s[..guion];
            var partes = s.Split('.');
            if (partes.Length == 2) s += ".0";
            return Version.TryParse(s, out var v) ? v : null;
        }
        catch { return null; }
    }

    /// <summary>
    /// Descarga el exe a %LOCALAPPDATA%\LunaOptimizer\update y comprueba el
    /// SHA-256 publicado. Lanza si el hash no coincide (archivo alterado o
    /// descarga cortada): nunca se instala algo sin verificar.
    /// </summary>
    public static async Task<string> DescargarAsync(UpdateInfo info, IProgress<double>? progreso, CancellationToken token = default)
    {
        if (string.IsNullOrEmpty(info.UrlSha))
            throw new InvalidOperationException("El release no publica el SHA-256: no se instala sin poder verificarlo.");

        string carpeta = Path.Combine(SettingsStore.CarpetaDatos, "update");
        Directory.CreateDirectory(carpeta);
        string destino = Path.Combine(carpeta, $"LunaOptimizer-{info.Version}.exe");
        string parcial = destino + ".parcial";

        try
        {
            using (var resp = await Http.GetAsync(info.UrlExe, HttpCompletionOption.ResponseHeadersRead, token).ConfigureAwait(false))
            {
                resp.EnsureSuccessStatusCode();
                long total = resp.Content.Headers.ContentLength ?? info.Tamano;
                await using var origen = await resp.Content.ReadAsStreamAsync(token).ConfigureAwait(false);
                await using var salida = new FileStream(parcial, FileMode.Create, FileAccess.Write, FileShare.None, 81920, true);
                var buffer = new byte[81920];
                long leido = 0;
                int n;
                while ((n = await origen.ReadAsync(buffer, token).ConfigureAwait(false)) > 0)
                {
                    await salida.WriteAsync(buffer.AsMemory(0, n), token).ConfigureAwait(false);
                    leido += n;
                    if (total > 0) progreso?.Report((double)leido / total);
                }
            }

            string esperado = await LeerShaAsync(info.UrlSha, token).ConfigureAwait(false);
            string real = await HashAsync(parcial, token).ConfigureAwait(false);
            if (!string.Equals(esperado, real, StringComparison.OrdinalIgnoreCase))
                throw new InvalidDataException(
                    $"El SHA-256 no coincide (publicado {esperado[..Math.Min(12, esperado.Length)]}…, descargado {real[..12]}…). Se descarta la descarga.");

            if (File.Exists(destino)) File.Delete(destino);
            File.Move(parcial, destino);
            return destino;
        }
        catch
        {
            try { if (File.Exists(parcial)) File.Delete(parcial); } catch { }
            throw;
        }
    }

    private static async Task<string> LeerShaAsync(string url, CancellationToken token)
    {
        string texto = await Http.GetStringAsync(url, token).ConfigureAwait(false);
        // formato: "<hex>  LunaOptimizer.exe"
        var primera = texto.Split(new[] { ' ', '\t', '\r', '\n' }, StringSplitOptions.RemoveEmptyEntries).FirstOrDefault() ?? "";
        return primera.Trim().ToLowerInvariant();
    }

    private static async Task<string> HashAsync(string ruta, CancellationToken token)
    {
        await using var fs = new FileStream(ruta, FileMode.Open, FileAccess.Read, FileShare.Read, 81920, true);
        using var sha = SHA256.Create();
        byte[] hash = await sha.ComputeHashAsync(fs, token).ConfigureAwait(false);
        return Convert.ToHexString(hash).ToLowerInvariant();
    }

    public static void AbrirPagina(UpdateInfo info)
    {
        try
        {
            string url = string.IsNullOrEmpty(info.Pagina) ? $"https://github.com/{Repo}/releases" : info.Pagina;
            Process.Start(new ProcessStartInfo(url) { UseShellExecute = true });
        }
        catch { }
    }
}
