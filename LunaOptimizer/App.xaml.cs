using System.Diagnostics;
using System.IO;
using System.Windows;
using System.Windows.Threading;
using LunaOptimizer.Services;

namespace LunaOptimizer;

/// <summary>
/// Interaction logic for App.xaml
/// </summary>
public partial class App : Application
{
    /// true una vez que la ventana principal se esta cerrando: durante el apagado
    /// no tiene sentido registrar/avisar de errores (p. ej. el DllNotFound que
    /// algunos modulos nativos lanzan al descargarse de la memoria).
    internal static volatile bool Cerrando;

    /// <summary>true mientras Windows se está apagando/reiniciando: en ese caso el
    /// cierre NO se cancela para no bloquear el apagado del equipo.</summary>
    internal static volatile bool ApagandoSistema;

    private const string NombreMutex = "LunaOptimizer_InstanciaUnica";
    /// <summary>Evento con el que una segunda instancia pide a la que ya corre que
    /// muestre su ventana (aunque esté escondida en la bandeja).</summary>
    private const string NombreEventoMostrar = "LunaOptimizer_Mostrar";
    private Mutex? _instanceMutex;
    private EventWaitHandle? _eventoMostrar;
    private Thread? _hiloMostrar;

    public App()
    {
        // Toda la app se muestra en espanol: los numeros y las fechas tambien.
        // Sin esto, en un Windows en otro idioma se mezclaban "59.66 GB" con
        // "0,5 GB" en la misma pantalla.
        try
        {
            var es = System.Globalization.CultureInfo.GetCultureInfo("es-AR");
            System.Globalization.CultureInfo.DefaultThreadCurrentCulture = es;
            System.Globalization.CultureInfo.DefaultThreadCurrentUICulture = es;
            Thread.CurrentThread.CurrentCulture = es;
            Thread.CurrentThread.CurrentUICulture = es;
        }
        catch { }

        SessionEnding += (_, _) => ApagandoSistema = true;
        DispatcherUnhandledException += OnDispatcherUnhandledException;
        AppDomain.CurrentDomain.UnhandledException += OnDomainUnhandled;
        TaskScheduler.UnobservedTaskException += OnUnobservedTask;
    }

    /// Prueba del actualizador sin UI:
    ///   --update-check [version]     busca y compara contra la version indicada
    ///   --update-download [version]  ademas descarga y verifica el SHA-256
    ///   --update-install <exe>       aplica el reemplazo (sandbox)
    private static void EjecutarUpdateCli(string[] args)
    {
        var linea = new System.Text.StringBuilder();
        try
        {
            int idxInst = Array.FindIndex(args, a => a.Equals("--update-install", StringComparison.OrdinalIgnoreCase));
            if (idxInst >= 0 && idxInst + 1 < args.Length)
            {
                bool aplicado = UpdateInstaller.Instalar(args[idxInst + 1], out string err);
                linea.AppendLine($"install_ok={aplicado} error={err}");
                File.WriteAllText(Path.Combine(Path.GetTempPath(), "luna_update.txt"), linea.ToString());
                return;
            }

            bool beta = SettingsStore.Current.CanalBeta;
            var over = args.Select(a => UpdateService.Parsear(a)).FirstOrDefault(v => v is not null);
            var actual = over ?? UpdateService.VersionActual();
            linea.AppendLine($"actual={actual} canal={(beta ? "beta" : "estable")}");

            var info = UpdateService.BuscarAsync(beta, CancellationToken.None, actual).GetAwaiter().GetResult();
            if (info is null)
            {
                linea.AppendLine("resultado=al dia");
            }
            else
            {
                linea.AppendLine($"resultado={info.Tag} version={info.Version} beta={info.EsBeta} bytes={info.Tamano}");
                linea.AppendLine($"notas_chars={info.Notas.Length} pagina={info.Pagina}");

                if (args.Any(a => a.StartsWith("--update-download", StringComparison.OrdinalIgnoreCase)))
                {
                    var sw = System.Diagnostics.Stopwatch.StartNew();
                    var progreso = new Progress<double>(p => { if (p >= 1) linea.AppendLine($"descarga_completa_ms={sw.ElapsedMilliseconds}"); });
                    string exe = UpdateService.DescargarAsync(info, progreso).GetAwaiter().GetResult();
                    linea.AppendLine($"descargado={exe} bytes={new FileInfo(exe).Length} sha256=OK");
                }
            }
        }
        catch (Exception ex) { linea.AppendLine("error=" + ex); }
        try { File.WriteAllText(Path.Combine(Path.GetTempPath(), "luna_update.txt"), linea.ToString()); } catch { }
    }

    /// Mide los tres caminos calientes y deja el resultado en %TEMP%\luna_bench.txt
    private static void EjecutarBench()
    {
        var linea = new System.Text.StringBuilder();
        try
        {
            var sw = System.Diagnostics.Stopwatch.StartNew();
            var (f, b) = TempCleaner.MeasureTemp();
            linea.AppendLine($"medir_temp_ms={sw.ElapsedMilliseconds} archivos={f} bytes={b}");

            sw.Restart();
            var r = TempCleaner.Limpiar(null, CancellationToken.None, null);
            linea.AppendLine($"limpiar_ms={sw.ElapsedMilliseconds} borrados={r.FilesDeleted} liberados={r.BytesFreed} errores={r.Errors}");
            foreach (var l in r.Log) linea.AppendLine("  log: " + l);

            sw.Restart();
            var def = DefenderService.GetEstadoAsync(CancellationToken.None).GetAwaiter().GetResult();
            linea.AppendLine($"defender_ms={sw.ElapsedMilliseconds} disponible={def.Disponible} antivirus={def.Antivirus} tiempo_real={def.TiempoReal} error={def.Error}");

            sw.Restart();
            string arranque = StartupService.TiempoArranqueTexto();
            linea.AppendLine($"arranque_ms={sw.ElapsedMilliseconds} tiempo={arranque}");

            var (pantalla, pico) = MediaGuard.Diagnostico();
            linea.AppendLine($"media_pantalla_completa={pantalla} pico_audio={pico:F3} boost_aborta={MediaGuard.PantallaCompleta()}");

            sw.Restart();
            var boost = MemoryBoost.Boost();
            linea.AppendLine($"boost_ms={sw.ElapsedMilliseconds} recortados={boost.trimmed} ganado_mb={boost.gainedMB} uso_antes={boost.usoAntesMB} uso_despues={boost.usoDespuesMB}");
        }
        catch (Exception ex) { linea.AppendLine("error: " + ex); }
        try { File.WriteAllText(Path.Combine(Path.GetTempPath(), "luna_bench.txt"), linea.ToString()); } catch { }
    }

    /// Instancia unica CON red de seguridad. Si ya hay otra LunaOptimizer con
    /// ventana, se la enfoca y esta sale. Si la que existe NO tiene ninguna ventana
    /// quedo "zombi" porque su cierre anterior fallo; ver OnClosing de MainWindow),
    /// se la termina y arranca esta. Antes ese caso dejaba la app inservible para
    /// siempre: el mutex seguia tomado y cada intento salia en silencio.
    protected override void OnStartup(StartupEventArgs e)
    {
        if (e.Args.Any(a => a.StartsWith("--update", StringComparison.OrdinalIgnoreCase)))
        {
            EjecutarUpdateCli(e.Args);
            Environment.Exit(0);
            return;
        }

        // Modo de medicion (soporte/pruebas): limpia y anota cuanto tarda, sin abrir la ventana.
        if (e.Args.Any(a => a.Equals("--bench", StringComparison.OrdinalIgnoreCase)))
        {
            EjecutarBench();
            Environment.Exit(0);
            return;
        }

        ThemeManager.Init();
        if (!TomarMutex())
        {
            // Puede estar viva pero escondida en la bandeja: se le pide por evento
            // que muestre su ventana (MainWindowHandle es 0 si está oculta).
            if (SenalarMostrar(2500)) { Environment.Exit(0); }
            if (EnfocarExistente(800)) { Environment.Exit(0); }

            CerrarInstanciasSinVentana();
            bool logrado = false;
            for (int i = 0; i < 20 && !logrado; i++)
            {
                Thread.Sleep(200);
                logrado = TomarMutex();
            }
            if (!logrado) { Environment.Exit(0); }
        }
        base.OnStartup(e);
        IniciarEscuchaMostrar();
    }

    /// <summary>
    /// Pide a la instancia que ya corre que muestre su ventana y espera hasta
    /// esperaMs a que aparezca. Devuelve true si la ventana quedó visible.
    /// </summary>
    private static bool SenalarMostrar(int esperaMs)
    {
        try
        {
            if (!EventWaitHandle.TryOpenExisting(NombreEventoMostrar, out var ev))
                return false;
            using (ev) ev.Set();
        }
        catch { return false; }

        var limite = DateTime.UtcNow.AddMilliseconds(esperaMs);
        while (DateTime.UtcNow < limite)
        {
            foreach (var p in Process.GetProcesses())
            {
                using (p)
                {
                    try
                    {
                        if (!p.ProcessName.StartsWith("LunaOptimizer", StringComparison.OrdinalIgnoreCase)) continue;
                        if (p.MainWindowHandle != IntPtr.Zero) return true;
                    }
                    catch { }
                }
            }
            Thread.Sleep(200);
        }
        return false;
    }

    /// <summary>Hilo que escucha el evento de "mostrame" de una segunda instancia.</summary>
    private void IniciarEscuchaMostrar()
    {
        try
        {
            _eventoMostrar = new EventWaitHandle(false, EventResetMode.AutoReset, NombreEventoMostrar);
            _hiloMostrar = new Thread(() =>
            {
                while (true)
                {
                    try { _eventoMostrar.WaitOne(); } catch { return; }
                    try
                    {
                        Dispatcher.BeginInvoke(new Action(() =>
                        {
                            if (MainWindow is MainWindow mw) mw.MostrarDesdeBandeja();
                            else if (Windows.Count > 0 && Windows[0] is MainWindow w) w.MostrarDesdeBandeja();
                        }));
                    }
                    catch { }
                }
            })
            { IsBackground = true, Name = "LunaOptimizer mostrar" };
            _hiloMostrar.Start();
        }
        catch (Exception ex) { AppLog.Error(ex, "escucha bandeja"); }
    }

    /// Toma el mutex de instancia unica. Devuelve false si otra instancia lo tiene.
    private bool TomarMutex()
    {
        try
        {
            var m = new Mutex(true, NombreMutex, out bool primera);
            if (!primera) { m.Dispose(); return false; }
            _instanceMutex = m;
            return true;
        }
        catch
        {
            // Si el sistema no deja crear el mutex, no bloqueamos el arranque.
            _instanceMutex = null;
            return true;
        }
    }

    /// Busca una ventana de LunaOptimizer y la trae al frente. Reintenta hasta
    /// esperaMs por si la otra instancia todavia esta arrancando.
    private static bool EnfocarExistente(int esperaMs)
    {
        var limite = DateTime.UtcNow.AddMilliseconds(esperaMs);
        while (true)
        {
            foreach (var p in Process.GetProcesses())
            {
                using (p)
                {
                    string n;
                    try { n = p.ProcessName; } catch { continue; }
                    if (!n.StartsWith("LunaOptimizer", StringComparison.OrdinalIgnoreCase)) continue;
                    IntPtr h = p.MainWindowHandle;
                    if (h == IntPtr.Zero) continue;
                    ShowWindow(h, 9);              // SW_RESTORE
                    SetForegroundWindow(h);
                    return true;
                }
            }
            if (DateTime.UtcNow >= limite) return false;
            Thread.Sleep(250);
        }
    }

    /// Termina las instancias de LunaOptimizer que llevan mas de 10 s sin ventana
    /// (zombis). El umbral evita matar otra copia que todavia esta arrancando.
    private static void CerrarInstanciasSinVentana()
    {
        int yo = Environment.ProcessId;
        foreach (var p in Process.GetProcesses())
        {
            using (p)
            {
                try
                {
                    if (p.Id == yo) continue;
                    string n;
                    try { n = p.ProcessName; } catch { continue; }
                    if (!n.StartsWith("LunaOptimizer", StringComparison.OrdinalIgnoreCase)) continue;
                    if (p.MainWindowHandle != IntPtr.Zero) continue;
                    if ((DateTime.Now - p.StartTime).TotalSeconds < 10) continue;
                    p.Kill(true);
                    p.WaitForExit(3000);
                }
                catch { }
            }
        }
    }

    [System.Runtime.InteropServices.DllImport("user32.dll")]
    private static extern bool SetForegroundWindow(IntPtr hWnd);

    [System.Runtime.InteropServices.DllImport("user32.dll")]
    private static extern bool ShowWindow(IntPtr hWnd, int nCmdShow);

    /// Error en el hilo de UI: se registra y se continua (no cerrar la app).
    private void OnDispatcherUnhandledException(object sender, DispatcherUnhandledExceptionEventArgs e)
    {
        e.Handled = true;
        if (Cerrando) return;
        WriteLog(e.Exception);
        try
        {
            MessageBox.Show(
                $"Se produjo un error y se ha ignorado, la app sigue funcionando.\n\n{e.Exception.Message}",
                "LunaOptimizer", MessageBoxButton.OK, MessageBoxImage.Warning);
        }
        catch { }

        // Red de seguridad: si el error nos dejo sin ninguna ventana, salir. Un
        // proceso vivo pero sin interfaz solo sirve para retener el mutex y que la
        // app no vuelva a abrirse nunca mas.
        try
        {
            if (Windows.Count == 0)
            {
                Cerrando = true;
                Environment.Exit(1);
            }
        }
        catch { }
    }

    /// Excepcion no controlada fuera del hilo de UI: solo registrar.
    private void OnDomainUnhandled(object sender, UnhandledExceptionEventArgs e)
    {
        if (Cerrando) return;
        if (e.ExceptionObject is Exception ex) WriteLog(ex);
    }

    /// Tareas en segundo plano con excepciones sin observar.
    private void OnUnobservedTask(object? sender, UnobservedTaskExceptionEventArgs e)
    {
        WriteLog(e.Exception);
        e.SetObserved();
    }

    private static void WriteLog(Exception ex) => AppLog.Error(ex);
}
