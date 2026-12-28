using System.Diagnostics;
using System.IO;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media.Imaging;
using System.Windows.Threading;
using LunaOptimizer.Models;
using LunaOptimizer.Services;

namespace LunaOptimizer.Views;

public partial class ProcessesView : UserControl
{
    private readonly Action<string>? status;
    private readonly DispatcherTimer timer = new();
    private bool refreshing, closing, pending, warm;
    private string order = "Ram";
    private bool descending = true;
    private List<Row> snapshot = new();
    private Row? Current => Rows.SelectedItem as Row;

    internal sealed record Row(string Name, string Path, ProcessInfo[] Items, BitmapSource? Icon,
        bool Audio, bool Known, bool Sampled, bool Hung, double Ram, double Cpu)
    {
        public string Ids => string.Join(", ", Items.Select(p => p.Pid));
        public bool Safe => Known && !Audio && Items.All(p => p.CanKill && p.Started != 0);
        public string State => Audio ? "Audio activo" : !Known ? "Audio sin verificar" : !Safe ? "Protegido" : "";
        public string Subtitle => string.Join(" · ", new[] { Hung ? "No responde" : "", State,
            Items.Length == 1 ? $"PID {Ids}" : $"{Items.Length} procesos" }.Where(s => s.Length > 0));
        public string Detail => $"{Name} · {Subtitle}\nPID: {Ids}\n{Path}";
        public string Memory => Ram >= 1024 ? $"{Ram/1024:F1} GB" : $"{Ram:F0} MB";
        public string Load => Sampled ? $"{Cpu:F1} %" : "—";
        public Visibility Fallback => Icon == null ? Visibility.Visible : Visibility.Collapsed;
        public double Bar { get; init; }
        public bool Matches(string query) => Name.Contains(query, StringComparison.OrdinalIgnoreCase)
            || (Name + ".exe").Equals(query, StringComparison.OrdinalIgnoreCase)
            || (int.TryParse(query, out var pid) && Items.Any(p => p.Pid == pid));
    }

    public ProcessesView(Action<string>? status = null)
    {
        this.status = status;
        InitializeComponent();
        timer.Tick += (_, _) => { timer.Stop(); Refresh(); };
        Loaded += (_, _) => Refresh();
        UpdateActions();
    }

    private static List<Row> Read(bool grouped, bool all)
    {
        var processes = ProcessService.GetProcesses(onlySafe: false, withIcons: false, snapshot: true);
        var visible = ProcessService.VisibleWindowPids();
        bool known = MediaGuard.TrySessions(out var audio);
        var playing = processes.Where(p => audio.Contains(p.Pid)).Select(p => p.Name).ToHashSet(StringComparer.OrdinalIgnoreCase);
        var list = new List<Row>();
        foreach (var group in processes.GroupBy(p => grouped && p.Path.Length > 0 ? p.Path : $"#{p.Pid}", StringComparer.OrdinalIgnoreCase))
        {
            if (!all && !group.Any(p => p.CanKill && visible.Contains(p.Pid))) continue;
            var items = group.OrderBy(p => p.Pid).ToArray();
            var first = items[0];
            var icon = first.Path.Length == 0 ? null : ProcessService.GetIconCached(first.Path);
            list.Add(new Row(first.Name, first.Path, items, icon, playing.Contains(first.Name), known,
                items.Any(p => ProcessService.HasSample(p.Pid)), items.Any(p => p.Status != "OK"),
                items.Sum(p => p.RamMB), Math.Min(100,items.Sum(p => p.CpuPct))));
        }
        return list;
    }

    private async void Refresh()
    {
        if (refreshing || closing) { pending = true; return; }
        timer.Stop();
        refreshing = true;
        try
        {
            do
            {
                pending = false;
                bool grouped = Group.IsChecked == true, all = All.IsChecked == true;
                var data = await Task.Run(() => Read(grouped, all));
                if (!IsLoaded) return;
                if (pending) continue;
                snapshot = data;
                Apply();
            } while (pending);
        }
        catch (Exception ex) { snapshot.Clear(); Apply(); Empty.Text = "No se pudo leer la lista. Pulsá F5."; status?.Invoke(ex.Message); }
        finally
        {
            refreshing = false;
            if (IsLoaded && (!warm || Auto.IsChecked == true))
            {
                timer.Interval = TimeSpan.FromMilliseconds(warm ? 2000 : 1200);
                warm = true;
                timer.Start();
            }
        }
    }

    private static ScrollViewer? FindScroll(DependencyObject node)
    {
        if (node is ScrollViewer scroll) return scroll;
        for (int i = 0; i < System.Windows.Media.VisualTreeHelper.GetChildrenCount(node); i++)
            if (FindScroll(System.Windows.Media.VisualTreeHelper.GetChild(node, i)) is { } child) return child;
        return null;
    }

    private void Apply()
    {
        string q = Search.Text.Trim();
        Hint.Visibility = Search.Text.Length == 0 ? Visibility.Visible : Visibility.Collapsed;
        Clear.Visibility = Search.Text.Length == 0 ? Visibility.Collapsed : Visibility.Visible;
        var previous = Current?.Items.FirstOrDefault();
        var data = snapshot.Where(p => p.Matches(q)).ToList();
        double max = Math.Max(1, data.Select(p => p.Ram).DefaultIfEmpty().Max());
        var sorted = order switch
        {
            "Name" => descending ? data.OrderByDescending(r => r.Name) : data.OrderBy(r => r.Name),
            "Cpu" => descending ? data.OrderByDescending(r => r.Cpu) : data.OrderBy(r => r.Cpu),
            _ => descending ? data.OrderByDescending(r => r.Ram) : data.OrderBy(r => r.Ram)
        };
        var rows = sorted.ThenBy(r => r.Name).ThenBy(r => r.Items[0].Pid)
            .Select(r => r with { Bar = 64 * r.Ram / max }).ToList();
        var scroll = FindScroll(Rows);
        double offset = scroll?.VerticalOffset ?? 0;
        Rows.ItemsSource = rows;
        Rows.SelectedItem = previous == null ? null : rows.FirstOrDefault(r => r.Items.Any(p => p.Pid == previous.Pid && p.Started == previous.Started));
        scroll?.ScrollToVerticalOffset(offset);
        string Mark(string tag) => order != tag ? "" : descending ? " ↓" : " ↑";
        ByName.Content = "Nombre" + Mark("Name");
        ByRam.Content = "RAM" + Mark("Ram");
        ByCpu.Content = "CPU" + Mark("Cpu");
        int n = rows.Sum(r => r.Items.Length);
        Count.Text = Group.IsChecked == true ? $"{rows.Count} grupos · {n} procesos" : $"{n} procesos";
        Empty.Text = q.Length > 0 ? "Sin coincidencias. Esc para borrar." : "Sin aplicaciones visibles. Probá «Ver todos».";
        Empty.Visibility = rows.Count == 0 ? Visibility.Visible : Visibility.Collapsed;
        UpdateActions();
    }

    private void UpdateActions()
    {
        var row = Current;
        Location.IsEnabled = row?.Path.Length > 0;
        Copy.IsEnabled = row != null;
        End.IsEnabled = !closing && row?.Safe == true;
        End.ToolTip = row == null ? "Seleccioná una fila" : row.Safe ? $"Cerrar {row.Name} y sus procesos secundarios" : row.State;
        Details.Text = row == null ? "Seleccioná una fila para ver sus acciones" : $"{row.Name} · PID {row.Ids}";
        Details.ToolTip = row?.Detail;
    }

    private void Selected(object sender, SelectionChangedEventArgs e) => UpdateActions();
    private void LeaveView(object sender, RoutedEventArgs e) { timer.Stop(); warm = false; }
    private void Change(object sender, RoutedEventArgs e) => Refresh();
    private void Reload(object sender, RoutedEventArgs e) => Refresh();
    private void Filter(object sender, TextChangedEventArgs e) { if (IsInitialized) { Apply(); Top(); } }
    private void Top() { if (Rows.Items.Count > 0) Rows.ScrollIntoView(Rows.Items[0]); }
    private void Reset(object sender, RoutedEventArgs e) { Search.Clear(); Search.Focus(); }
    private void Order(object sender, RoutedEventArgs e)
    {
        string next = (string)((Button)sender).Tag;
        descending = next == order ? !descending : next != "Name";
        order = next;
        Apply(); Top();
    }

    private void Keys(object sender, KeyEventArgs e)
    {
        if (e.Key == Key.F && Keyboard.Modifiers == ModifierKeys.Control) { Search.Focus(); Search.SelectAll(); }
        else if (e.Key == Key.Escape) Reset(sender,e);
        else if (e.Key == Key.F5) Refresh();
        else return;
        e.Handled = true;
    }

    private void Open(object sender, RoutedEventArgs e)
    {
        try
        {
            if (Current is not Row r || !File.Exists(r.Path)) { status?.Invoke("Archivo no disponible."); return; }
            Process.Start(new ProcessStartInfo(System.IO.Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.Windows), "explorer.exe"),
                $"/select,\"{r.Path}\""))?.Dispose();
        }
        catch (Exception ex) { status?.Invoke(ex.Message); }
    }

    private void CopyIds(object sender, RoutedEventArgs e)
    {
        try { if (Current is Row r) { Clipboard.SetText(r.Ids); status?.Invoke("PID copiado: " + r.Ids); } }
        catch { status?.Invoke("Portapapeles ocupado. Volvé a intentar."); }
    }

    private static string CloseChecked(Row row)
    {
        if (!MediaGuard.TrySessions(out var active)) return "No se pudo comprobar el audio. Cierre cancelado.";
        if (AppCloser.ArbolCompleto(row.Items.Select(p => p.Pid)).Overlaps(active))
            return "Hay audio activo en esta aplicación. Cierre cancelado.";
        foreach (var item in row.Items)
        {
            using var p = Process.GetProcessById(item.Pid);
            if (active.Contains(item.Pid) || ProcessService.IsProtected(p.ProcessName,p.Id) ||
                p.StartTime.ToUniversalTime().Ticks != item.Started || p.MainModule?.FileName != row.Path)
                return "El proceso cambió o está protegido. Actualizá la lista.";
        }
        return AppCloser.Cerrar(row.Name, row.Items.Select(p => p.Pid).ToList()).Detalle;
    }

    private async void CloseApp(object sender, RoutedEventArgs e)
    {
        if (closing || Current is not { Safe: true } row) return;
        closing = true; timer.Stop(); UpdateActions();
        try
        {
            string targets = row.Items.Length > 6 ? $"{row.Items.Length} procesos" : $"PID: {row.Ids}";
            if (MessageBox.Show(Window.GetWindow(this), $"¿Cerrar {row.Name} y sus procesos secundarios?\n\n{targets}\nPodés perder cambios sin guardar.",
                "Cerrar aplicación", MessageBoxButton.YesNo, MessageBoxImage.Warning, MessageBoxResult.No) == MessageBoxResult.Yes)
            {
                string result = await Task.Run(() => CloseChecked(row));
                status?.Invoke(result);
            }
        }
        catch (Exception ex) { status?.Invoke("Cierre cancelado: " + ex.Message); }
        finally { closing = false; UpdateActions(); if (IsLoaded) Refresh(); }
    }
}
