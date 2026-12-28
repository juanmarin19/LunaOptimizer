using System.Diagnostics;
using System.IO;
using System.Runtime.InteropServices;
using Microsoft.Win32.SafeHandles;

namespace LunaOptimizer.Services;

public static class MemoryBoost
{
    [DllImport("psapi.dll")]
    private static extern bool EmptyWorkingSet(SafeProcessHandle process);

    [DllImport("kernel32.dll", SetLastError = true)]
    private static extern SafeProcessHandle OpenProcess(uint access, bool inherit, int pid);

    [DllImport("user32.dll")]
    private static extern IntPtr GetForegroundWindow();

    [DllImport("user32.dll")]
    private static extern uint GetWindowThreadProcessId(IntPtr window, out int pid);

    private static readonly SemaphoreSlim Gate = new(1, 1);
    private static readonly HashSet<string> Media = new(StringComparer.OrdinalIgnoreCase)
    {
        "audiodg", "AudioSrv", "Discord", "Spotify", "SpotifyAB.SpotifyMusic", "vlc",
        "mpv", "obs64", "obs32", "Teams", "ms-teams", "Zoom", "WhatsApp", "Telegram",
        "chrome", "msedge", "firefox", "opera", "brave", "vivaldi", "msedgewebview2",
        "Music.UI", "Video.UI", "MediaPlayer", "wmplayer", "SystemSettings", "ShellExperienceHost"
    };

    internal static bool Candidate(string name, int pid, int session, int currentSession,
        long bytes, HashSet<int> visible, HashSet<int> audio, HashSet<string> excluded)
        => session > 0 && session == currentSession && bytes >= 48L * 1024 * 1024
           && !ProcessService.IsProtected(name, pid) && !Media.Contains(name)
           && !visible.Contains(pid) && !audio.Contains(pid) && !excluded.Contains(name);

    public static (int trimmed, long gainedMB, long usoAntesMB, long usoDespuesMB, string log, bool multimedia)
        Boost(CancellationToken token = default)
    {
        Gate.Wait(token);
        try { return Run(token); }
        finally { Gate.Release(); }
    }

    private static (int, long, long, long, string, bool) Run(CancellationToken token)
    {
        var (total, free) = ProcessService.GetMemory();
        long before = Math.Max(0, total - free);
        int trimmed = 0;
        var timer = Stopwatch.StartNew();
        (int, long, long, long, string, bool) Finish(string reason, bool blocked = false)
        {
            var (totalAfter, available) = ProcessService.GetMemory();
            long after = Math.Max(0, totalAfter - available);
            string log = $"RAM selectiva: {trimmed} procesos, {before} -> {after} MB, {timer.ElapsedMilliseconds} ms. {reason}";
            GuardarLog(log);
            return (trimmed, Math.Max(0, available - free), before, after, log, blocked && trimmed == 0);
        }

        if (MediaGuard.PantallaCompleta() || !MediaGuard.TrySessions(out var audio))
            return Finish("Pantalla completa o audio no verificable.", true);

        using var self = Process.GetCurrentProcess();
        int session = self.SessionId;
        var visible = ProcessService.VisibleWindowPids();
        var excluded = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        var candidates = new List<(Process App, long Size, TimeSpan Cpu)>();
        var processes = Process.GetProcesses();
        try
        {
            // Proteger también los procesos auxiliares con el mismo nombre.
            foreach (var p in processes)
            {
                if (!visible.Contains(p.Id) && !audio.Contains(p.Id)) continue;
                try { excluded.Add(p.ProcessName); } catch { }
            }
            foreach (var p in processes)
            {
                token.ThrowIfCancellationRequested();
                try
                {
                    if (!Candidate(p.ProcessName, p.Id, p.SessionId, session, p.WorkingSet64, visible, audio, excluded)) continue;
                    if (p.PriorityClass is ProcessPriorityClass.High or ProcessPriorityClass.RealTime or ProcessPriorityClass.AboveNormal) continue;
                    if (DateTime.Now - p.StartTime < TimeSpan.FromMinutes(1)) continue;
                    candidates.Add((p, p.WorkingSet64, p.TotalProcessorTime));
                }
                catch (Exception ex) when (ex is InvalidOperationException or System.ComponentModel.Win32Exception or NotSupportedException) { }
            }

            if (candidates.Count == 0) return Finish("Sin candidatos.");
            Task.Delay(500, token).GetAwaiter().GetResult();
            long nextCheck = 0;
            foreach (var (p, _, cpu) in candidates.OrderByDescending(c => c.Size))
            {
                token.ThrowIfCancellationRequested();
                if (timer.ElapsedMilliseconds >= nextCheck)
                {
                    if (MediaGuard.PantallaCompleta() || !MediaGuard.TrySessions(out var now) || !now.IsSubsetOf(audio))
                        return Finish("Cambio de actividad multimedia.", true);
                    visible.UnionWith(ProcessService.VisibleWindowPids());
                    nextCheck = timer.ElapsedMilliseconds + 150;
                }
                try
                {
                    // Abrir con QUERY_INFORMATION y SET_QUOTA, sin PROCESS_ALL_ACCESS.
                    using var handle = OpenProcess(0x0400 | 0x0100, false, p.Id);
                    if (handle.IsInvalid || p.HasExited || visible.Contains(p.Id)) continue;
                    GetWindowThreadProcessId(GetForegroundWindow(), out int foreground);
                    if (foreground == p.Id || p.TotalProcessorTime != cpu || p.MainWindowHandle != IntPtr.Zero) continue;
                    if (!EmptyWorkingSet(handle)) continue;
                    trimmed++;
                }
                catch (Exception ex) when (ex is InvalidOperationException or System.ComponentModel.Win32Exception or NotSupportedException) { continue; }
                Task.Delay(audio.Count > 0 ? 100 : 45, token).GetAwaiter().GetResult();
            }
            return Finish($"Evaluados: {candidates.Count}. Sesiones de audio protegidas: {audio.Count}.");
        }
        finally { foreach (var p in processes) p.Dispose(); }
    }

    private static void GuardarLog(string texto)
    {
        try
        {
            string dir = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "LunaOptimizer");
            Directory.CreateDirectory(dir);
            File.AppendAllText(Path.Combine(dir, "boost.log"),
                $"[{DateTime.Now:HH:mm:ss}] {texto.Replace("\r\n", " | ")}{Environment.NewLine}");
        }
        catch { }
    }

    /// Habilita un privilegio del token actual (la app ya corre elevada).
}
