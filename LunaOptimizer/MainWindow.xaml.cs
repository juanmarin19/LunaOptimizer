using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Interop;
using System.Windows.Media.Animation;
using System.Windows.Threading;
using LunaOptimizer.Services;
using LunaOptimizer.Views;

namespace LunaOptimizer;

/// <summary>
/// Ventana principal: barra de titulo propia, rail de navegacion estilo PC Manager
/// y un unico host de contenido. Las vistas se crean bajo demanda (lazy) para que
/// el arranque sea inmediato.
/// </summary>
public partial class MainWindow : Window
{
    private HomeView? _home;
    private ProcessesView? _processes;
    private CleanerView? _cleaner;
    private DeepCleanView? _deep;
    private GamesView? _games;
    private HealthView? _health;
    private AppsView? _apps;
    private ProtectionView? _protection;
    private StorageView? _storage;
    private StartupView? _startup;
    private ToolboxView? _toolbox;
    private SettingsView? _settings;

    private HomeView Home => _home ??= new HomeView(Navigate, SetStatus);
    private ProcessesView Processes => _processes ??= new ProcessesView(SetStatus);
    private CleanerView Cleaner => _cleaner ??= new CleanerView(Navigate);
    private DeepCleanView Deep => _deep ??= new DeepCleanView(Navigate, SetStatus);
    private GamesView Games => _games ??= new GamesView(Navigate, SetStatus);
    private HealthView Health => _health ??= new HealthView(Navigate, SetStatus);
    private AppsView Apps => _apps ??= new AppsView(SetStatus);
    private ProtectionView Protection => _protection ??= new ProtectionView(Navigate, SetStatus);
    private StorageView Storage => _storage ??= new StorageView(Navigate, SetStatus);
    private StartupView Startup => _startup ??= new StartupView(Navigate, SetStatus);
    private ToolboxView Toolbox => _toolbox ??= new ToolboxView(Navigate);
    private SettingsView Settings => _settings ??= new SettingsView(Navigate, SetStatus, ApplyTheme);

    private readonly DispatcherTimer _memTimer;
    private readonly DispatcherTimer _smartTimer;
    private bool _smartBusy;
    private DateTime _ultimoSmart = DateTime.MinValue;

    // --- Bandeja del sistema ---
    private System.Windows.Forms.NotifyIcon? _tray;
    private bool _saliendo;
    private bool _avisoBandejaMostrado;

    public MainWindow()
    {
        InitializeComponent();
        InitTray();

        Host.Content = Home;
        // CULTURA_DBG
        try { TxtVersion.Text = System.Globalization.CultureInfo.CurrentCulture.Name + " " + (59.66).ToString("F2"); } catch { }

        SourceInitialized += (_, _) =>
        {
            IntPtr hwnd = new WindowInteropHelper(this).Handle;
            MicaHelper.TryEnable(hwnd);
            ThemeManager.Registrar(this, RootBorder, hwnd);
            UpdateThemeIcon();
        };

        try
        {
            var v = System.Reflection.Assembly.GetExecutingAssembly().GetName().Version;
            TxtVersion.Text = v is null ? "v?" : $"v{v.Major}.{v.Minor}.{v.Build}";
        }
        catch { TxtVersion.Text = "v?"; }

        // Pagina inicial opcional (utilidad de soporte y pruebas):
        //   LunaOptimizer.exe --page=protect
        try
        {
            var arg = Environment.GetCommandLineArgs()
                .FirstOrDefault(a => a.StartsWith("--page=", StringComparison.OrdinalIgnoreCase));
            if (arg is not null) Navigate(arg["--page=".Length..]);
        }
        catch { }

        _memTimer = new DispatcherTimer { Interval = TimeSpan.FromSeconds(3) };
        _memTimer.Tick += (_, _) => { try { _home?.UpdateMemory(); } catch { } };
        _memTimer.Start();

        // "Smart Boost" de PC Manager: optimiza solo cuando el equipo lo necesita.
        _smartTimer = new DispatcherTimer { Interval = TimeSpan.FromSeconds(60) };
        _smartTimer.Tick += (_, _) => _ = SmartBoostTickAsync();
        _smartTimer.Start();

        // Busqueda silenciosa de actualizaciones al abrir (no bloquea ni avisa
        // con popup: solo deja el aviso en la barra de estado).
        UpdateService.Detectada += MostrarBotonDescarga;
        UpdateThemeIcon();
        if (SettingsStore.Current.BuscarAlIniciar) _ = BuscarActualizacionAsync();
    }

    private UpdateInfo? _actualizacion;

    /// <summary>
    /// Muestra el circulo con la flecha al lado del interruptor de tema cuando
    /// hay una version nueva; lo esconde cuando ya no hay nada pendiente.
    /// </summary>
    private void MostrarBotonDescarga(UpdateInfo? info)
    {
        Dispatcher.Invoke(() =>
        {
            _actualizacion = info;
            if (info is null)
            {
                BtnDescarga.Visibility = Visibility.Collapsed;
                return;
            }
            BtnDescarga.ToolTip = $"Actualizar a {info.Tag}";
            BtnDescarga.Visibility = Visibility.Visible;
        });
    }

    private async void BtnDescarga_Click(object sender, RoutedEventArgs e)
    {
        if (_actualizacion is null) return;

        BtnDescarga.IsEnabled = false;
        var info = _actualizacion;
        SetStatus($"Descargando {info.Tag}…");
        try
        {
            var progreso = new Progress<double>(p => SetStatus($"Descargando {info.Tag}… {p * 100:F0}%"));
            string exe = await UpdateService.DescargarAsync(info, progreso);
            SetStatus("Verificado. Reiniciando para instalar…");
            if (UpdateInstaller.Instalar(exe, out string error))
            {
                await Task.Delay(500);
                Application.Current.Shutdown();
            }
            else
            {
                BtnDescarga.IsEnabled = true;
                SetStatus("No se pudo preparar la actualización: " + error);
            }
        }
        catch (Exception ex)
        {
            BtnDescarga.IsEnabled = true;
            SetStatus("Error al descargar la actualización: " + ex.Message);
            AppLog.Error(ex, "actualizar desde el titulo");
        }
    }

    private async Task BuscarActualizacionAsync()
    {
        try
        {
            var info = await UpdateService.BuscarAsync(SettingsStore.Current.CanalBeta);
            if (info is not null)
                SetStatus($"Actualización {info.Tag} disponible: pulsá el círculo de descarga de la barra de título.");
        }
        catch { }
    }

    private void TitleBar_MouseLeftButtonDown(object sender, MouseButtonEventArgs e)
    {
        if (e.ButtonState != MouseButtonState.Pressed) return;
        try { DragMove(); } catch { }
    }

    private void BtnMin_Click(object sender, RoutedEventArgs e) => WindowState = WindowState.Minimized;

    private void BtnClose_Click(object sender, RoutedEventArgs e)
    {
        if (SettingsStore.Current.CerrarATray && !App.ApagandoSistema) OcultarEnBandeja(true);
        else { _saliendo = true; Close(); }
    }

    private int _clicsTema;
    private DateTime _ultimoClicTema = DateTime.MinValue;

    /// <summary>
    /// Cambia el tema. Si se pulsa 5 veces seguidas (menos de 1,2 s entre clic y
    /// clic) se desbloquea el tema rojo; si ya esta en rojo, cualquier clic vuelve
    /// al tema claro.
    /// </summary>
    private void BtnTheme_Click(object sender, RoutedEventArgs e)
    {
        var ahora = DateTime.UtcNow;
        if ((ahora - _ultimoClicTema).TotalMilliseconds > 1200) _clicsTema = 0;
        _ultimoClicTema = ahora;

        if (++_clicsTema >= 5)
        {
            _clicsTema = 0;
            ThemeManager.SetRojo();
            UpdateThemeIcon();
            SetStatus("Tema rojo desbloqueado. Tocá el icono de llama para salir.");
            return;
        }

        ThemeManager.Toggle();
        UpdateThemeIcon();
        SetStatus("Listo.");
    }

    public void ApplyTheme(bool oscuro)
    {
        ThemeManager.Set(oscuro);
        UpdateThemeIcon();
    }

    private void UpdateThemeIcon()
    {
        try
        {
            if (ThemeManager.Modo == ThemeManager.ModoTema.Rojo)
            {
                ThemeIcon.Data = (System.Windows.Media.Geometry)FindResource("I.Flame");
                ThemeIcon.SetResourceReference(System.Windows.Shapes.Shape.StrokeProperty, "B_Accent");
            }
            else
            {
                ThemeIcon.Data = (System.Windows.Media.Geometry)FindResource(
                    ThemeManager.Oscuro ? "I.Sun" : "I.Moon");
                ThemeIcon.SetResourceReference(System.Windows.Shapes.Shape.StrokeProperty, "B_Sub");
            }
        }
        catch { }
    }

    public void SetStatus(string texto)
    {
        try
        {
            if (Dispatcher.CheckAccess()) TxtStatus.Text = texto;
            else Dispatcher.BeginInvoke(() => TxtStatus.Text = texto);
        }
        catch { }
    }

    private void AnimateIn()
    {
        try
        {
            Host.BeginAnimation(UIElement.OpacityProperty, null);
            var a = new DoubleAnimation(0, 1, TimeSpan.FromMilliseconds(150))
            {
                EasingFunction = new CubicEase { EasingMode = EasingMode.EaseOut }
            };
            Host.BeginAnimation(UIElement.OpacityProperty, a);
            Scroller.ScrollToTop();
        }
        catch { }
    }

    /// <summary>
    /// Cierre real. Se hace aqui, antes del apagado interno de WPF, porque en un
    /// exe de archivo unico la telemetria de WPF intenta cargar
    /// System.Diagnostics.Tracing y el proceso quedaba vivo sin ventana (y con el
    /// mutex de instancia unica bloqueaba los siguientes arranques).
    /// </summary>
    protected override void OnClosing(System.ComponentModel.CancelEventArgs e)
    {
        // La X no cierra: esconde en la bandeja (PC Manager hace lo mismo).
        // Al apagar Windows o al elegir "Salir" del menu, si cierra de verdad.
        if (!_saliendo && !App.ApagandoSistema && SettingsStore.Current.CerrarATray)
        {
            e.Cancel = true;
            OcultarEnBandeja(true);
            return;
        }

        base.OnClosing(e);
        App.Cerrando = true;
        DisposeTray();
        Environment.Exit(0);
    }

    protected override void OnClosed(EventArgs e)
    {
        base.OnClosed(e);
        App.Cerrando = true;
        Environment.Exit(0);
    }

    private void ClearNav()
    {
        NavHome.IsChecked = false;
        NavProtect.IsChecked = false;
        NavStorage.IsChecked = false;
        NavProc.IsChecked = false;
        NavClean.IsChecked = false;
        NavTools.IsChecked = false;
        NavApps.IsChecked = false;
        NavSettings.IsChecked = false;
    }

    private void Show(UserControl vista)
    {
        Host.Content = vista;
        AnimateIn();
    }

    /// <summary>Navegacion por nombre (tarjetas del Inicio, acciones de revision...).</summary>
    public void Navigate(string destino)
    {
        switch (destino)
        {
            case "protect":
            case "proteccion":
                NavProtect.IsChecked = true; break;
            case "storage":
            case "almacen":
                NavStorage.IsChecked = true; break;
            case "proc":
                NavProc.IsChecked = true; break;
            case "clean":
                NavClean.IsChecked = true; break;
            case "apps":
                NavApps.IsChecked = true; break;
            case "tools":
                NavTools.IsChecked = true; break;
            case "settings":
                NavSettings.IsChecked = true; break;
            case "deep":
            case "deepclean":
                ShowDeep("home"); break;
            case "startup":
                ShowStartup(); break;
            case "games":
                ShowGames(); break;
            case "health":
                ShowHealth(); break;
            default:
                NavHome.IsChecked = true; break;
        }
    }

    private void ShowDeep(string back)
    {
        ClearNav();
        Deep.BackTarget = back;
        Show(Deep);
        Deep.OnShown();
    }

    private void ShowStartup()
    {
        ClearNav();
        Show(Startup);
        Startup.OnShown();
    }

    private void ShowGames()
    {
        ClearNav();
        Show(Games);
    }

    private void ShowHealth()
    {
        ClearNav();
        Show(Health);
        Health.Refresh();
    }

    private void NavHome_Checked(object sender, RoutedEventArgs e)
    {
        if (Host is null) return;
        Show(Home);
        Home.Refresh();
    }

    private void NavProtect_Checked(object sender, RoutedEventArgs e)
    {
        if (Host is null) return;
        Show(Protection);
        Protection.OnShown();
    }

    private void NavStorage_Checked(object sender, RoutedEventArgs e)
    {
        if (Host is null) return;
        Show(Storage);
        Storage.OnShown();
    }

    private void NavProc_Checked(object sender, RoutedEventArgs e)
    {
        if (Host is null) return;
        Show(Processes);
        Processes.Refresh();
    }

    private void NavClean_Checked(object sender, RoutedEventArgs e)
    {
        if (Host is null) return;
        Show(Cleaner);
    }

    private void NavApps_Checked(object sender, RoutedEventArgs e)
    {
        if (Host is null) return;
        Show(Apps);
        Apps.Refresh();
    }

    private void NavTools_Checked(object sender, RoutedEventArgs e)
    {
        if (Host is null) return;
        Show(Toolbox);
    }

    private void NavSettings_Checked(object sender, RoutedEventArgs e)
    {
        if (Host is null) return;
        Show(Settings);
        Settings.Refresh();
    }


    // ===================== Bandeja del sistema =====================

    private void InitTray()
    {
        try
        {
            var ico = CargarIconoBandeja();
            if (ico is null) return;

            _tray = new System.Windows.Forms.NotifyIcon
            {
                Icon = ico,
                Text = "LunaOptimizer",
                Visible = true,
                ContextMenuStrip = CrearMenuBandeja(),
            };
            _tray.MouseClick += (_, e) =>
            {
                if (e.Button == System.Windows.Forms.MouseButtons.Left) MostrarDesdeBandeja();
            };
            _tray.DoubleClick += (_, _) => MostrarDesdeBandeja();
        }
        catch (Exception ex) { AppLog.Error(ex, "bandeja del sistema"); }
    }

    private System.Windows.Forms.ContextMenuStrip CrearMenuBandeja()
    {
        var menu = new System.Windows.Forms.ContextMenuStrip();

        var abrir = new System.Windows.Forms.ToolStripMenuItem("Abrir LunaOptimizer");
        abrir.Font = new System.Drawing.Font(abrir.Font, System.Drawing.FontStyle.Bold);
        abrir.Click += (_, _) => MostrarDesdeBandeja();

        var optimizar = new System.Windows.Forms.ToolStripMenuItem("Optimizar ahora");
        optimizar.Click += (_, _) =>
        {
            MostrarDesdeBandeja();
            NavHome.IsChecked = true;
            Home.OptimizarAhora();
        };

        var salir = new System.Windows.Forms.ToolStripMenuItem("Salir");
        salir.Click += (_, _) => SalirDeVerdad();

        menu.Items.Add(abrir);
        menu.Items.Add(optimizar);
        menu.Items.Add(new System.Windows.Forms.ToolStripSeparator());
        menu.Items.Add(salir);
        return menu;
    }

    /// <summary>Icono de la bandeja: el .ico embebido del proyecto (o el del exe).</summary>
    private static System.Drawing.Icon? CargarIconoBandeja()
    {
        try
        {
            var s = System.Windows.Application
                .GetResourceStream(new Uri("pack://application:,,,/LunaOptimizer.ico"))?.Stream;
            if (s is not null) return new System.Drawing.Icon(s);
        }
        catch { }

        try
        {
            string? exe = Environment.ProcessPath;
            return exe is null ? null : System.Drawing.Icon.ExtractAssociatedIcon(exe);
        }
        catch { return null; }
    }

    /// <summary>Muestra, restaura y enfoca la ventana (desde el icono o de otra instancia).</summary>
    public void MostrarDesdeBandeja()
    {
        if (!Dispatcher.CheckAccess())
        {
            Dispatcher.BeginInvoke(new Action(MostrarDesdeBandeja));
            return;
        }
        try
        {
            Show();
            if (WindowState == WindowState.Minimized) WindowState = WindowState.Normal;
            Activate();
            // Topmost ida y vuelta: fuerza el foco aunque Windows lo niegue.
            Topmost = true;
            Topmost = false;
            Focus();
        }
        catch (Exception ex) { AppLog.Error(ex, "mostrar desde bandeja"); }
    }

    private void OcultarEnBandeja(bool avisar)
    {
        Hide();
        if (avisar && !_avisoBandejaMostrado && _tray is not null)
        {
            _avisoBandejaMostrado = true;
            try
            {
                _tray.ShowBalloonTip(4000, "LunaOptimizer",
                    "Sigue ejecutándose en la bandeja del sistema. Un clic en el icono la vuelve a abrir.",
                    System.Windows.Forms.ToolTipIcon.Info);
            }
            catch { }
        }
    }

    private void SalirDeVerdad()
    {
        _saliendo = true;
        DisposeTray();
        Close();
    }

    private void DisposeTray()
    {
        try
        {
            if (_tray is not null)
            {
                _tray.Visible = false;
                _tray.Dispose();
                _tray = null;
            }
        }
        catch { }
    }

    /// <summary>
    /// Smart Boost: si el usuario lo activo en Ajustes, cada minuto se mira si la
    /// RAM o los temporales pasan del umbral y, solo entonces, se liberan. Nunca
    /// se ejecuta si hay video/juego/musica en curso (MediaGuard) ni mas de una
    /// vez cada 10 minutos.
    /// </summary>
    private async Task SmartBoostTickAsync()
    {
        try
        {
            var cfg = SettingsStore.Current;
            if (!cfg.SmartBoost || _smartBusy) return;
            if ((DateTime.Now - _ultimoSmart).TotalMinutes < 10) return;

            var (total, libre) = ProcessService.GetMemory();
            if (total <= 0) return;
            int uso = (int)Math.Round((total - libre) * 100.0 / total);

            long temp = 0;
            if (uso < cfg.SmartBoostRamPct)
                temp = await Task.Run(() => TempCleaner.MeasureTemp().bytes);

            bool porRam = uso >= cfg.SmartBoostRamPct;
            bool porTemp = temp >= cfg.SmartBoostTempMB * 1048576L;
            if (!porRam && !porTemp) return;
            if (await Task.Run(MediaGuard.EstaActivo)) return;

            _smartBusy = true;
            _ultimoSmart = DateTime.Now;
            SetStatus(porRam ? "Smart Boost: memoria alta, liberando..." : "Smart Boost: limpiando temporales...");
            var boost = await Task.Run(() => MemoryBoost.Boost());
            var r = await TempCleaner.QuickCleanAsync();
            SetStatus($"Smart Boost: {TempCleaner.FormatBytes(r.BytesFreed)} liberados, " +
                      $"RAM en uso {boost.usoAntesMB / 1024.0:F1} GB -> {boost.usoDespuesMB / 1024.0:F1} GB.");
            _home?.Refresh();
        }
        catch (Exception ex) { AppLog.Error(ex, "smart boost"); }
        finally { _smartBusy = false; }
    }
}
