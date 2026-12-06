using System.Diagnostics;
using System.IO;
using System.Windows;
using System.Windows.Controls;
using LunaOptimizer.Services;

namespace LunaOptimizer.Views;

public partial class SettingsView : UserControl
{
    private readonly Action<string> _go;
    private readonly Action<string> _status;
    private readonly Action<bool> _tema;
    private bool _cargando;

    public SettingsView(Action<string> go, Action<string> status, Action<bool> aplicarTema)
    {
        InitializeComponent();
        _go = go;
        _status = status;
        _tema = aplicarTema;
        Loaded += (_, _) => Refresh();
    }

    public void Refresh()
    {
        _cargando = true;
        var cfg = SettingsStore.Current;
        ChkOscuro.IsChecked = ThemeManager.Oscuro;
        ChkSmart.IsChecked = cfg.SmartBoost;
        ChkInicio.IsChecked = StartupService.AutoStartPropio;
        ChkBandera.IsChecked = cfg.CerrarATray;
        PanelUmbrales.IsEnabled = cfg.SmartBoost;
        PanelUmbrales.Opacity = cfg.SmartBoost ? 1 : 0.55;
        TxtRamUmbral.Text = $"{cfg.SmartBoostRamPct}%";
        TxtTempUmbral.Text = $"{cfg.SmartBoostTempMB} MB";

        try
        {
            var v = System.Reflection.Assembly.GetExecutingAssembly().GetName().Version;
            TxtVersion.Text = v is null ? "" : $"Version {v.Major}.{v.Minor}.{v.Build}";
        }
        catch { }

        ChkBeta.IsChecked = cfg.CanalBeta;
        var ver = UpdateService.VersionActual();
        TxtUpdEstado.Text = $"Instalada v{ver.Major}.{ver.Minor}.{ver.Build}";
        BtnInstalarUpd.Visibility = Visibility.Collapsed;

        TxtDatos.Text = SettingsStore.CarpetaDatos;
        _cargando = false;
    }

    private void ChkOscuro_Click(object sender, RoutedEventArgs e)
    {
        if (_cargando) return;
        _tema(ChkOscuro.IsChecked == true);
        _status(ChkOscuro.IsChecked == true ? "Tema oscuro." : "Tema claro.");
    }

    private void ChkSmart_Click(object sender, RoutedEventArgs e)
    {
        if (_cargando) return;
        var cfg = SettingsStore.Current;
        cfg.SmartBoost = ChkSmart.IsChecked == true;
        SettingsStore.Save();
        PanelUmbrales.IsEnabled = cfg.SmartBoost;
        PanelUmbrales.Opacity = cfg.SmartBoost ? 1 : 0.55;
        _status(cfg.SmartBoost ? "Smart Boost activado." : "Smart Boost desactivado.");
    }

    private void ChkInicio_Click(object sender, RoutedEventArgs e)
    {
        if (_cargando) return;
        bool on = ChkInicio.IsChecked == true;
        StartupService.AutoStartPropio = on;
        bool real = StartupService.AutoStartPropio;
        if (real != on)
        {
            ChkInicio.IsChecked = real;
            _status("No se pudo cambiar el inicio automatico.");
        }
        else _status(on ? "LunaOptimizer se abrirá con Windows." : "LunaOptimizer ya no se abrirá solo.");
    }

    private void ChkBandera_Click(object sender, RoutedEventArgs e)
    {
        if (_cargando) return;
        var cfg = SettingsStore.Current;
        cfg.CerrarATray = ChkBandera.IsChecked == true;
        SettingsStore.Save();
        _status(cfg.CerrarATray
            ? "Al cerrar, LunaOptimizer seguirá en la bandeja."
            : "Al cerrar, LunaOptimizer se cerrará del todo.");
    }


    // ===================== Actualizaciones =====================

    private UpdateInfo? _actualizacion;

    private void ChkBeta_Click(object sender, RoutedEventArgs e)
    {
        if (_cargando) return;
        SettingsStore.Current.CanalBeta = ChkBeta.IsChecked == true;
        SettingsStore.Save();
        _status(SettingsStore.Current.CanalBeta
            ? "Se incluirán las versiones beta."
            : "Solo versiones estables.");
    }

    private async void BtnBuscarUpd_Click(object sender, RoutedEventArgs e)
    {
        BtnBuscarUpd.IsEnabled = false;
        BtnInstalarUpd.Visibility = Visibility.Collapsed;
        TxtUpdEstado.Text = "Buscando actualizaciones…";
        try
        {
            _actualizacion = await UpdateService.BuscarAsync(SettingsStore.Current.CanalBeta);
            var v = UpdateService.VersionActual();
            if (_actualizacion is null)
            {
                TxtUpdEstado.Text = $"Estás al día (v{v.Major}.{v.Minor}.{v.Build}).";
                _status("No hay actualizaciones disponibles.");
                return;
            }

            string mb = _actualizacion.Tamano > 0
                ? $" · {_actualizacion.Tamano / 1048576.0:F1} MB"
                : "";
            TxtUpdEstado.Text = $"Nueva versión {_actualizacion.Tag}{(_actualizacion.EsBeta ? " (beta)" : "")}{mb}";
            BtnInstalarUpd.Content = $"Actualizar a {_actualizacion.Tag}";
            BtnInstalarUpd.Visibility = Visibility.Visible;
            _status($"Actualización disponible: {_actualizacion.Tag}.");
        }
        catch (Exception ex)
        {
            TxtUpdEstado.Text = "No se pudo comprobar: " + ex.Message;
        }
        finally { BtnBuscarUpd.IsEnabled = true; }
    }

    private async void BtnInstalarUpd_Click(object sender, RoutedEventArgs e)
    {
        if (_actualizacion is null) return;

        var ok = MessageBox.Show(
            $"Se va a descargar e instalar {_actualizacion.Tag}.\n\n" +
            "· Se verifica el SHA-256 publicado antes de instalar.\n" +
            "· La app se cierra y se vuelve a abrir sola.\n" +
            "· Si la versión nueva no arranca, se restaura la anterior.\n\n¿Continuar?",
            "Actualizar LunaOptimizer", MessageBoxButton.YesNo, MessageBoxImage.Question);
        if (ok != MessageBoxResult.Yes) return;

        BtnBuscarUpd.IsEnabled = false;
        BtnInstalarUpd.IsEnabled = false;
        UpdBar.Visibility = Visibility.Visible;
        UpdBar.Value = 0;
        var prog = new Progress<double>(p => UpdBar.Value = Math.Round(p * 100));
        try
        {
            TxtUpdEstado.Text = "Descargando…";
            string exe = await UpdateService.DescargarAsync(_actualizacion, prog);
            TxtUpdEstado.Text = "SHA-256 verificado. Preparando el reinicio…";

            if (UpdateInstaller.Instalar(exe, out string error))
            {
                TxtUpdEstado.Text = "Instalando: la app se reiniciará sola.";
                await Task.Delay(600);
                Application.Current.Shutdown();
            }
            else
            {
                TxtUpdEstado.Text = "No se pudo preparar la actualización: " + error;
                _status("La actualización no se pudo preparar.");
            }
        }
        catch (Exception ex)
        {
            TxtUpdEstado.Text = "Error al actualizar: " + ex.Message;
            AppLog.Error(ex, "actualizar");
        }
        finally
        {
            BtnBuscarUpd.IsEnabled = true;
            BtnInstalarUpd.IsEnabled = true;
            UpdBar.Visibility = Visibility.Collapsed;
        }
    }

    private void RamMenos_Click(object sender, RoutedEventArgs e) => AjustarRam(-5);
    private void RamMas_Click(object sender, RoutedEventArgs e) => AjustarRam(5);

    private void AjustarRam(int delta)
    {
        var cfg = SettingsStore.Current;
        cfg.SmartBoostRamPct = Math.Clamp(cfg.SmartBoostRamPct + delta, 60, 99);
        SettingsStore.Save();
        TxtRamUmbral.Text = $"{cfg.SmartBoostRamPct}%";
    }

    private void TempMenos_Click(object sender, RoutedEventArgs e) => AjustarTemp(-256);
    private void TempMas_Click(object sender, RoutedEventArgs e) => AjustarTemp(256);

    private void AjustarTemp(int delta)
    {
        var cfg = SettingsStore.Current;
        cfg.SmartBoostTempMB = Math.Clamp(cfg.SmartBoostTempMB + delta, 256, 10240);
        SettingsStore.Save();
        TxtTempUmbral.Text = $"{cfg.SmartBoostTempMB} MB";
    }

    private void BtnAbrirDatos_Click(object sender, RoutedEventArgs e)
    {
        try
        {
            Directory.CreateDirectory(SettingsStore.CarpetaDatos);
            Process.Start(new ProcessStartInfo("explorer.exe", "\"" + SettingsStore.CarpetaDatos + "\"")
                { UseShellExecute = true });
        }
        catch (Exception ex) { _status("No se pudo abrir la carpeta: " + ex.Message); }
    }

    private void BtnLog_Click(object sender, RoutedEventArgs e)
    {
        try
        {
            string log = Path.Combine(SettingsStore.CarpetaDatos, "errores.log");
            if (!File.Exists(log))
            {
                _status("No hay errores registrados.");
                return;
            }
            Process.Start(new ProcessStartInfo(log) { UseShellExecute = true });
        }
        catch (Exception ex) { _status("No se pudo abrir el registro: " + ex.Message); }
    }

    private void BtnRepo_Click(object sender, RoutedEventArgs e)
    {
        try
        {
            Process.Start(new ProcessStartInfo("https://github.com/juanmarin19/LunaOptimizer")
                { UseShellExecute = true });
        }
        catch { }
    }
}
