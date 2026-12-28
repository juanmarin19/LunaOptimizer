using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Windows.Media.Imaging;
using LunaOptimizer.Models;

namespace LunaOptimizer.Services;

public static class IconHelper
{
    [DllImport("shell32.dll", CharSet = CharSet.Auto)]
    private static extern IntPtr ExtractAssociatedIcon(IntPtr hInst, System.Text.StringBuilder lpIconPath, ref ushort lpiIcon);

    [DllImport("user32.dll")]
    private static extern bool DestroyIcon(IntPtr hIcon);

    public static BitmapSource? Extract(string exePath)
    {
        try
        {
            var sb = new System.Text.StringBuilder(exePath, 260);
            ushort idx = 0;
            IntPtr hIcon = ExtractAssociatedIcon(IntPtr.Zero, sb, ref idx);
            if (hIcon == IntPtr.Zero) return null;
            try
            {
                var src = System.Windows.Interop.Imaging.CreateBitmapSourceFromHIcon(
                    hIcon, System.Windows.Int32Rect.Empty,
                    BitmapSizeOptions.FromWidthAndHeight(20, 20));
                src.Freeze();
                return src;
            }
            finally { DestroyIcon(hIcon); }
        }
        catch { return null; }
    }
}

public static class ProcessService
{
    private delegate bool EnumWindowsProc(IntPtr hWnd, IntPtr lParam);

    [DllImport("user32.dll")]
    private static extern bool EnumWindows(EnumWindowsProc lpEnumFunc, IntPtr lParam);

    [DllImport("user32.dll")]
    private static extern bool IsWindowVisible(IntPtr hWnd);

    [DllImport("user32.dll")]
    private static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint lpdwProcessId);

    private static readonly HashSet<string> ProtectedNames = new(StringComparer.OrdinalIgnoreCase)
    {
        "explorer", "csrss", "wininit", "services", "lsass", "smss", "winlogon",
        "dwm", "system", "registry", "idle", "fontdrvhost", "wdf01000",
        "svchost", "memory compression", "sihost", "taskhostw", "audiodg",
        "securityhealthservice", "wudfhost",
        // motor de Defender y demas servicios que no conviene tocar
        "msmpeng", "sgrmbroker", "searchindexer", "spoolsv", "defendersessionhelper",
    };

    // ConcurrentDictionary: GetProcesses corre en Task.Run y el refresco
    // "Auto 2s" puede solapar dos pasadas, asi que el acceso debe ser seguro.
    private static readonly System.Collections.Concurrent.ConcurrentDictionary<string, BitmapSource?> _iconCache = new(StringComparer.OrdinalIgnoreCase);

    /// Hosts de Windows que aunque se puedan cerrar no son aplicaciones del
    /// usuario (los mismos que omite PC Manager), mas este propio programa.
    private static readonly HashSet<string> NotApps = new(StringComparer.OrdinalIgnoreCase)
    {
        "textinputhost", "searchhost", "searchui", "startmenuexperiencehost",
        "shellexperiencehost", "applicationframehost", "runtimebroker",
        "widgets", "peopleexperiencehost", "securityhealthsystray",
    };

    private static bool NotAnApp(string name)
        => NotApps.Contains(name) ||
           name.StartsWith("LunaOptimizer", StringComparison.OrdinalIgnoreCase);

    /// Procesos que tienen al menos una ventana visible: son las
    /// "aplicaciones" que el usuario puede ver y cerrar con seguridad.
    public static HashSet<int> VisibleWindowPids()    {
        var set = new HashSet<int>();
        try
        {
            EnumWindows((h, l) =>
            {
                try
                {
                    if (!IsWindowVisible(h)) return true;
                    uint pid;
                    GetWindowThreadProcessId(h, out pid);
                    if (pid > 0) set.Add((int)pid);
                }
                catch { }
                return true;
            }, IntPtr.Zero);
        }
        catch { }
        return set;
    }

    /// Criterio PC Manager: SOLO procesos de usuario con al menos una ventana
    /// visible. Antes se admitia tambien "exe bajo WindowsApps", pero eso cuela
    /// los runtimes de cualquier app Store (python, bash, git de Hermes, etc.)
    /// que no son apps y no tienen ventana. Ventana visible o no se muestra.
    private static bool EsAppVisible(int pid, HashSet<int> winPids) => winPids.Contains(pid);

    [DllImport("user32.dll")]
    private static extern bool IsHungAppWindow(IntPtr window);

    private static HashSet<int> HungPids()
    {
        var hung = new HashSet<int>();
        EnumWindows((h, _) =>
        {
            if (IsWindowVisible(h) && IsHungAppWindow(h))
            {
                GetWindowThreadProcessId(h, out uint pid);
                hung.Add((int)pid);
            }
            return true;
        }, IntPtr.Zero);
        return hung;
    }

    public static List<ProcessInfo> GetProcesses(string filter = "", bool onlySafe = true, bool withIcons = true, bool snapshot = false)
    {
        var list = new List<ProcessInfo>();
        using var self = Process.GetCurrentProcess();
        int currentSession = self.SessionId;
        string windowsRoot = Environment.GetFolderPath(Environment.SpecialFolder.Windows) + "\\";
        var hung = snapshot ? HungPids() : null;
        if (snapshot) { lock (CandadoCpu) MuestrearCpu(); }
        var winPids = onlySafe ? VisibleWindowPids() : null;
        foreach (var p in Process.GetProcesses())
        {
            string name;
            double ram;
            string path;
            try
            {
                name = p.ProcessName;
                ram = Math.Round(p.WorkingSet64 / 1024.0 / 1024.0, 1);
                try { path = p.MainModule?.FileName ?? ""; }
                catch { path = ""; } // MainModule suele fallar sin admin: no descartar el proceso
            }
            catch
            {
                try { p.Dispose(); } catch { }
                continue;
            }
            bool canKill = !ProtectedNames.Contains(name) && p.Id != Environment.ProcessId;
            if (onlySafe &&
                (!canKill || !EsAppVisible(p.Id, winPids!) || NotAnApp(name)))
            { try { p.Dispose(); } catch { } continue; }
            if (!string.IsNullOrWhiteSpace(filter) &&
                !name.Contains(filter, StringComparison.OrdinalIgnoreCase))
            { try { p.Dispose(); } catch { } continue; }
            long started = 0;
            if (snapshot)
            {
                try
                {
                    started = p.StartTime.ToUniversalTime().Ticks;
                    canKill &= p.SessionId == currentSession && p.SessionId != 0 && !NotAnApp(name)
                        && path.Length > 0 && !path.StartsWith(windowsRoot, StringComparison.OrdinalIgnoreCase);
                }
                catch { canKill = false; }
            }
            string status = "OK";
            try
            {
                if (snapshot ? hung!.Contains(p.Id) : !p.Responding)
                    status = "No responde";
            }
            catch { }
            BitmapSource? icon = null;
            if (withIcons && !string.IsNullOrEmpty(path))
                icon = GetIconCached(path);
            list.Add(new ProcessInfo { Started = started, Pid = p.Id, Name = name, RamMB = ram, Status = status, Path = path, Icon = icon, CanKill = canKill, CpuPct = CpuDe(p.Id) });
            try { p.Dispose(); } catch { }
        }
        return list.OrderByDescending(x => x.RamMB).ToList();
    }

    internal static BitmapSource? GetIconCached(string exePath)
    {
        if (_iconCache.TryGetValue(exePath, out var cached)) return cached;
        var bmp = IconHelper.Extract(exePath);
        if (_iconCache.Count < 500) _iconCache.TryAdd(exePath, bmp);
        return bmp;
    }

    public static bool IsProtected(string name, int pid)
        => ProtectedNames.Contains(name) || pid == Environment.ProcessId;

    // ================= CPU =================
    // Se guarda el tiempo de CPU de la vuelta anterior y se calcula el delta
    // contra el tiempo real transcurrido: igual que el Administrador de tareas,
    // sin dormir el hilo (el primer refresco muestra vacio y el segundo ya tiene
    // numero). El refresco automatico es cada 2 s, asi que el delta es estable.
    private static readonly object CandadoCpu = new();
    private static readonly Dictionary<int, (TimeSpan Cpu, DateTime Cuando)> _cpuPrev = new();
    private static readonly int _nucleos = Math.Max(1, Environment.ProcessorCount);

    internal static void MuestrearCpu()
    {
        var ahora = DateTime.UtcNow;
        var vistos = new HashSet<int>();
        foreach (var p in Process.GetProcesses())
        {
            try
            {
                vistos.Add(p.Id);
                var cpu = p.TotalProcessorTime;
                if (_cpuPrev.TryGetValue(p.Id, out var prev))
                {
                    double ms = (ahora - prev.Cuando).TotalMilliseconds;
                    if (ms >= 200)
                    {
                        double pct = (cpu - prev.Cpu).TotalMilliseconds / (ms * _nucleos) * 100.0;
                        _cpuPrev[p.Id] = (cpu, ahora);
                        _cpuPct[p.Id] = Math.Clamp(pct, 0, 100);
                    }
                }
                else _cpuPrev[p.Id] = (cpu, ahora);
            }
            catch { }
            finally { try { p.Dispose(); } catch { } }
        }
        foreach (var k in _cpuPrev.Keys.Where(k => !vistos.Contains(k)).ToList()) _cpuPrev.Remove(k);
        foreach (var k in _cpuPct.Keys.Where(k => !vistos.Contains(k)).ToList()) _cpuPct.Remove(k);
    }

    private static readonly Dictionary<int, double> _cpuPct = new();

    internal static bool HasSample(int pid) { lock (CandadoCpu) return _cpuPct.ContainsKey(pid); }

    internal static double CpuDe(int pid)
    {
        lock (CandadoCpu) return _cpuPct.TryGetValue(pid, out var v) ? v : 0;
    }

    public static List<ProcessGroup> GetGroups(string filter = "", bool onlySafe = true)
    {
        lock (CandadoCpu) MuestrearCpu();
        // En modo seguro: primero descubre QUE programas cuentan (al menos un
        // proceso con ventana o app empaquetada) y luego agrupa TODOS los
        // procesos de esos nombres, como hace PC Manager (Brave 2.3 GB = todos
        // los brave.exe, no solo el que tiene ventana).
        // withIcons:false: no extraemos el icono de cientos de procesos que
        // luego se descartan; solo el de la app que queda en cada grupo.
        var all = GetProcesses(filter, onlySafe: false, withIcons: false);
        if (onlySafe)
        {
            var winPids = VisibleWindowPids();
            var appNames = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
            foreach (var p in all)
            {
                if (ProtectedNames.Contains(p.Name) || NotAnApp(p.Name)) continue;
                if (p.Pid != Environment.ProcessId && EsAppVisible(p.Pid, winPids))
                    appNames.Add(p.Name);
            }
            all = all.Where(p => appNames.Contains(p.Name)).ToList();
        }
        return all.GroupBy(p => p.Name, StringComparer.OrdinalIgnoreCase)
            .Select(g =>
            {
                var first = g.First();
                var pids = g.Select(p => p.Pid).OrderBy(i => i).ToList();
                return new ProcessGroup
                {
                    Name = first.Name,
                    Count = g.Count(),
                    TotalRamMB = Math.Round(g.Sum(p => p.RamMB), 1),
                    Pids = string.Join(", ", pids.Take(8)) + (pids.Count > 8 ? "..." : ""),
                    Status = g.Any(p => p.Status != "OK") ? "No responde" : "OK",
                    Path = first.Path,
                    Icon = string.IsNullOrEmpty(first.Path) ? null : GetIconCached(first.Path),
                    CanKill = g.All(p => p.CanKill),
                    PidList = pids,
                    CpuPct = Math.Round(Math.Min(100, g.Sum(p => p.CpuPct)), 1),
                    Hung = g.Any(p => p.Status != "OK"),
                };
            })
            .OrderByDescending(g => g.TotalRamMB)
            .ToList();
    }

    /// Mata por NOMBRE re-resolviendo los PIDs en el momento.
    /// Los PIDs guardados al refrescar (hasta 2 s antes) pueden reciclarse y
    /// apuntar a otro programa: por eso no se usan los de la lista.
    public static (int killed, int failed) KillGroup(ProcessGroup g)
    {
        if (ProtectedNames.Contains(g.Name)) return (0, 0);

        // Igual que PC Manager: cierre ordenado y, si no responde, Job Object con
        // todo el arbol (asi no quedan hijos huerfanos).
        var pids = new List<int>(g.PidList);
        if (pids.Count == 0)
        {
            try { pids.AddRange(Process.GetProcessesByName(g.Name).Select(p => { try { return p.Id; } finally { p.Dispose(); } })); }
            catch { return (0, 1); }
        }

        var r = AppCloser.Cerrar(g.Name, pids);
        return (r.Cerrados, r.Fallidos);
    }

    public static (bool ok, string msg) KillProcess(int pid)
    {
        try
        {
            string name;
            using (var p = Process.GetProcessById(pid))
            {
                name = p.ProcessName;
                if (IsProtected(name, pid))
                    return (false, $"Protegido: no se puede cerrar {name} del sistema.");
            }

            var r = AppCloser.Cerrar(name, new[] { pid });
            return (r.Fallidos == 0, r.Detalle);
        }
        catch (Exception ex) { return (false, ex.Message); }
    }

    /// Cierra el arbol completo (procesos hijo incluidos) y si no, al proceso suelto.
    private static bool KillCore(Process p)
    {
        try { p.Kill(entireProcessTree: true); return true; }
        catch
        {
            try { p.Kill(); return true; }
            catch { return false; }
        }
    }

    /// Reinicio "suave": cierra todas las aplicaciones del usuario (con ventana
    /// y de fondo) sin tocar el sistema. Igual que un apagado de Windows pero
    /// sin reiniciar: primero aviso de cierre ordenado (WM_CLOSE) para que las
    /// apps puedan guardar, espera corta y luego cierra lo que quede vivo.
    /// Solo cierra procesos de la sesion del usuario cuyo exe NO viva en
    /// C:\Windows (servicios, ctfmon, shellhost, lockapp... se conservan).
    public static (int closed, int failed) CloseAllApps(IProgress<string>? progress = null)
    {
        int mySession;
        try { mySession = Process.GetCurrentProcess().SessionId; } catch { mySession = -1; }
        string winDir = Environment.GetFolderPath(Environment.SpecialFolder.Windows);

        var targets = new List<Process>();
        foreach (var p in Process.GetProcesses())
        {
            try
            {
                string name = p.ProcessName;
                if (ProtectedNames.Contains(name) || NotAnApp(name)) { p.Dispose(); continue; }
                if (p.SessionId != mySession) { p.Dispose(); continue; }
                string path;
                try { path = p.MainModule?.FileName ?? ""; } catch { path = ""; }
                if (string.IsNullOrEmpty(path) ||
                    path.StartsWith(winDir, StringComparison.OrdinalIgnoreCase))
                { p.Dispose(); continue; }
                targets.Add(p);
            }
            catch { try { p.Dispose(); } catch { } }
        }
        progress?.Report($"Cerrando aplicaciones ({targets.Count} procesos)...");

        // 1) aviso de cierre ordenado a las que tienen ventana
        foreach (var p in targets)
        {
            try { if (p.MainWindowHandle != IntPtr.Zero) p.CloseMainWindow(); }
            catch { }
        }
        // 2) espera global de maximo 2 s para que guarden
        int deadline = Environment.TickCount + 2000;
        foreach (var p in targets)
        {
            try { p.WaitForExit(Math.Max(0, deadline - Environment.TickCount)); }
            catch { }
        }
        // 3) los que sigan vivos: cierre forzado del arbol completo
        int closed = 0, failed = 0;
        foreach (var p in targets)
        {
            try
            {
                if (p.HasExited) closed++;
                else if (KillCore(p))
                {
                    try { p.WaitForExit(1000); } catch { }
                    closed++;
                }
                else failed++;
            }
            catch { failed++; }
            finally { try { p.Dispose(); } catch { } }
        }
        return (closed, failed);
    }

    private const string MEM_DLL = "kernel32.dll";

    [StructLayout(LayoutKind.Sequential)]
    private struct MEMORYSTATUSEX
    {
        public uint dwLength;
        public uint dwMemoryLoad;
        public ulong ullTotalPhys;
        public ulong ullAvailPhys;
        public ulong ullTotalPageFile;
        public ulong ullAvailPageFile;
        public ulong ullTotalVirtual;
        public ulong ullAvailVirtual;
        public ulong ullAvailExtendedVirtual;
    }

    [DllImport(MEM_DLL, SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool GlobalMemoryStatusEx(ref MEMORYSTATUSEX lpBuffer);

    /// RAM total y disponible (MB). GlobalMemoryStatusEx: sin WMI, sin admin,
    /// sin coste por consulta — se llama cada pocos segundos desde el temporizador.
    public static (long totalMB, long freeMB) GetMemory()
    {
        var ms = new MEMORYSTATUSEX { dwLength = (uint)Marshal.SizeOf(typeof(MEMORYSTATUSEX)) };
        if (GlobalMemoryStatusEx(ref ms))
            return ((long)(ms.ullTotalPhys / 1048576UL), (long)(ms.ullAvailPhys / 1048576UL));
        try { return (GC.GetGCMemoryInfo().TotalAvailableMemoryBytes / 1048576, 0); }
        catch { return (0, 0); }
    }
}
