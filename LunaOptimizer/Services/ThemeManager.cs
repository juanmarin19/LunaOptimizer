using System.IO;
using System.Windows;
using System.Windows.Media;

namespace LunaOptimizer.Services;

/// Tema claro/oscuro: intercambia el diccionario Theme/Dark.xaml <-> Theme/Light.xaml,
/// aplica el modo oscuro al marco DWM y guarda la preferencia en disco.
internal static class ThemeManager
{
    private static readonly string Dir =
        Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "LunaOptimizer");

    private static readonly string FileTema = Path.Combine(Dir, "tema.txt");
    private static readonly string FileLog = Path.Combine(Dir, "tema.log");

    public enum ModoTema { Claro, Oscuro, Rojo }

    public static ModoTema Modo { get; private set; } = ModoTema.Oscuro;

    /// <summary>true salvo en el tema claro (el rojo tambien es oscuro para DWM).</summary>
    public static bool Oscuro => Modo != ModoTema.Claro;

    private static Window? _win;
    private static FrameworkElement? _raiz;

    /// Se llama antes de crear la ventana (App.OnStartup).
    public static void Init()
    {
        try
        {
            if (File.Exists(FileTema))
            {
                string s = File.ReadAllText(FileTema).Trim();
                Modo = s.Equals("rojo", StringComparison.OrdinalIgnoreCase) ? ModoTema.Rojo
                     : s.Equals("oscuro", StringComparison.OrdinalIgnoreCase) ? ModoTema.Oscuro
                     : ModoTema.Claro;
            }
            else
            {
                // Primera vez: se sigue la preferencia de Windows (PC Manager lo hace igual).
                Modo = SistemaOscuro() ? ModoTema.Oscuro : ModoTema.Claro;
            }
        }
        catch { Modo = ModoTema.Claro; }
        Aplicar(Modo, guardar: false);
    }

    private static bool SistemaOscuro()
    {
        try
        {
            using var clave = Microsoft.Win32.Registry.CurrentUser.OpenSubKey(
                @"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
            return clave?.GetValue("AppsUseLightTheme") is int v && v == 0;
        }
        catch { return false; }
    }

    /// Fija el tema (Ajustes y boton de la barra de titulo).
    public static void Set(bool oscuro) => Aplicar(oscuro ? ModoTema.Oscuro : ModoTema.Claro, guardar: true);

    /// Easter egg: tema rojo.
    public static void SetRojo() => Aplicar(ModoTema.Rojo, guardar: true);

    /// La ventana se registra tras inicializarse (hwnd disponible).
    public static void Registrar(Window win, FrameworkElement raiz, IntPtr hwnd)
    {
        _win = win;
        _raiz = raiz;
        MicaHelper.SetDarkMode(hwnd, Oscuro);
        AplicarFondos();
        Log($"ventana registrada esquinas={MicaHelper.EsquinasRedondas} tema={(Oscuro ? "oscuro" : "claro")}");
    }

    /// Alterna claro <-> oscuro. Si estas en rojo, vuelve al oscuro normal.
    public static void Toggle() =>
        Aplicar(Modo == ModoTema.Oscuro ? ModoTema.Claro : ModoTema.Oscuro, guardar: true);

    private static void Aplicar(ModoTema modo, bool guardar)
    {
        Modo = modo;
        bool oscuro = Modo != ModoTema.Claro;
        try
        {
            var dicts = Application.Current.Resources.MergedDictionaries;
            // Se sacan TODOS los diccionarios de tema (claro, oscuro y rojo): si queda
            // uno vivo, como va despues en la lista, gana el y el cambio no se ve.
            int indice = 0;
            for (int i = dicts.Count - 1; i >= 0; i--)
            {
                var src = dicts[i].Source?.OriginalString ?? "";
                if (src.Contains("Dark.xaml") || src.Contains("Light.xaml") || src.Contains("Red.xaml"))
                {
                    indice = i;
                    dicts.RemoveAt(i);
                }
            }
            var nueva = new ResourceDictionary
            {
                Source = new Uri(modo switch
                {
                    ModoTema.Rojo => "Theme/Red.xaml",
                    ModoTema.Oscuro => "Theme/Dark.xaml",
                    _ => "Theme/Light.xaml"
                }, UriKind.Relative)
            };
            dicts.Insert(indice, nueva);

            if (_win is not null)
            {
                MicaHelper.SetDarkMode(new System.Windows.Interop.WindowInteropHelper(_win).Handle, Oscuro);
                AplicarFondos();
            }
        }
        catch (Exception ex) { Log("error al aplicar tema: " + ex.Message); }

        if (guardar)
        {
            try
            {
                Directory.CreateDirectory(Dir);
                File.WriteAllText(FileTema, modo switch
                {
                    ModoTema.Rojo => "rojo",
                    ModoTema.Oscuro => "oscuro",
                    _ => "claro"
                });
            }
            catch { }
        }
        Log($"tema={modo} " + Colores());
    }

    /// Fondo solido de la ventana y de la capa raiz (misma clave que el tema).
    private static void AplicarFondos()
    {
        if (_win is null || _raiz is null) return;
        const string clave = "B_Window";
        _win.SetResourceReference(Window.BackgroundProperty, clave);
        _raiz.SetResourceReference(System.Windows.Controls.Border.BackgroundProperty, clave);
    }

    private static string Colores()
    {
        string Br(string k)
        {
            var b = Application.Current.TryFindResource(k) as SolidColorBrush;
            return b is null ? k + "=?" : k + "=" + b.Color;
        }
        return Br("B_Bg") + " " + Br("B_Card") + " " + Br("B_Text");
    }

    private static void Log(string s)
    {
        try
        {
            Directory.CreateDirectory(Dir);
            File.AppendAllText(FileLog, $"[{DateTime.Now:HH:mm:ss}] {s}{Environment.NewLine}");
        }
        catch { }
    }
}
