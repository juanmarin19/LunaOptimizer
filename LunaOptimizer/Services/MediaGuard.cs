using System.Runtime.InteropServices;

namespace LunaOptimizer.Services;

/// <summary>
/// Detecta si el usuario esta consumiendo multimedia para NO interrumpirla.
/// Motivo: purgar la lista standby / la cache de archivos o vaciar los working
/// sets de todo el sistema mientras se ve un video o se juega deja al reproductor
/// sin paginas en memoria y sin cache de disco -> tirones y, con decodificacion por
/// hardware, cuelgues. Igual que PC Manager: si hay algo reproduciendose, no se toca.
///
/// Dos señales independientes, ambas "best effort" (si fallan, no se bloquea nada):
///   1) Pantalla completa D3D / modo presentacion (SHQueryUserNotificationState):
///      cubre juegos y videos a pantalla completa.
///   2) Nivel de audio del dispositivo de salida por defecto
///      (IAudioMeterInformation::GetPeakValue): cubre cualquier cosa que suene,
///      incluido un video de YouTube en el navegador o musica de fondo.
/// </summary>
public static class MediaGuard
{
    /// Se puede desactivar si alguna vez molesta (p. ej. musica sonando siempre).
    public static bool ProteccionActiva { get; set; } = true;

    /// true si hay multimedia activa (video/juego/musica) y conviene no interrumpir.
    public static bool EstaActivo()
    {
        if (!ProteccionActiva) return false;
        try { if (PantallaCompletaOD3D()) return true; } catch { }
        if (!TrySessions(out var sessions) || sessions.Count != 0) return true;
        try { if (PicoActual() > UmbralPico) return true; } catch { return true; }
        return false;
    }

    public static bool PantallaCompleta()
    {
        if (!ProteccionActiva) return false;
        try { return PantallaCompletaOD3D(); } catch { return false; }
    }

    /// Diagnostico para --bench: que señal disparo y con que valor.
    public static (bool pantalla, float pico) Diagnostico()
    {
        bool pantalla = false;
        try { pantalla = PantallaCompletaOD3D(); } catch { }
        float pico = 0;
        try { pico = PicoActual(); } catch { }
        return (pantalla, pico);
    }

    /// Pico de audio actual del dispositivo de salida por defecto (0..1).
    /// 0 si no hay dispositivo o falla. Sirve tambien para diagnostico/logs.
    public static float PicoActual()
    {
        // El nivel fluctua (silencio entre notas): muestreamos unas veces y tomamos el pico.
        float pico = 0;
        object? meterObj = null;
        IMMDevice? dev = null;
        IMMDeviceEnumerator? enumerator = null;
        try
        {
            enumerator = (IMMDeviceEnumerator)new MMDeviceEnumerator();
            if (enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia, out dev) != 0 || dev is null)
                return 0;

            var iid = typeof(IAudioMeterInformation).GUID;
            if (dev.Activate(ref iid, CLSCTX_ALL, IntPtr.Zero, out meterObj) != 0 || meterObj is null)
                return 0;

            var meter = (IAudioMeterInformation)meterObj;
            for (int i = 0; i < 3; i++)
            {
                if (meter.GetPeakValue(out float p) != 0) break;
                if (p > pico) pico = p;
                if (i < 2) Thread.Sleep(40);
            }
            return pico;
        }
        finally
        {
            if (meterObj is not null && Marshal.IsComObject(meterObj)) Marshal.ReleaseComObject(meterObj);
            if (dev is not null && Marshal.IsComObject(dev)) Marshal.ReleaseComObject(dev);
            Release(enumerator);
        }
    }

    // ---------- Señal 1: pantalla completa / presentacion ----------

    [DllImport("shell32.dll")]
    private static extern int SHQueryUserNotificationState(out int state);

    private static bool PantallaCompletaOD3D()
    {
        // QUERY_USER_NOTIFICATION_STATE:
        // 1 NOT_PRESENT · 2 BUSY (app a pantalla completa) · 3 D3D FULL SCREEN
        // 4 PRESENTATION MODE · 5 ACCEPTS NOTIFICATIONS · 6 QUIET TIME · 7 APP
        if (SHQueryUserNotificationState(out int st) != 0) return false;
        return st is 2 or 3 or 4;
    }

    // ---------- Señal 2: audio sonando en la salida por defecto ----------

    private const int eRender = 0;
    private const int eMultimedia = 1;
    private const int CLSCTX_ALL = 0x17;
    private const float UmbralPico = 0.01f;   // ~ -40 dB: por encima se considera "suena"

    [ComImport, Guid("BCDE0395-E52F-467C-8E3D-C4579291692E")]
    private class MMDeviceEnumerator { }

    [ComImport, Guid("A95664D2-9614-4F35-A746-DE8DB63617E6"),
     InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface IMMDeviceEnumerator
    {
        [PreserveSig] int EnumAudioEndpoints(int dataFlow, int stateMask, out IDevices devices);
        [PreserveSig] int GetDefaultAudioEndpoint(int dataFlow, int role,
            [MarshalAs(UnmanagedType.Interface)] out IMMDevice endpoint);
    }

    [ComImport, Guid("D666063F-1587-4E43-81F1-B948E807363F"),
     InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface IMMDevice
    {
        [PreserveSig] int Activate(ref Guid iid, int clsCtx, IntPtr activationParams,
            [MarshalAs(UnmanagedType.IUnknown)] out object iface);
    }

    [ComImport, Guid("C02216F6-8C67-4B5B-9D00-D008E73E0064"),
     InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface IAudioMeterInformation
    {
        [PreserveSig] int GetPeakValue(out float peak);
    }

    // Enumerar reproducción y captura, incluso en salidas secundarias y pausas
    // entre muestras. Si una sesión no se puede atribuir, actuar con cautela.
    internal static bool TrySessions(out HashSet<int> active)
    {
        active = new();
        IMMDeviceEnumerator? source = null;
        IDevices? devices = null;
        try
        {
            source = (IMMDeviceEnumerator)new MMDeviceEnumerator();
            if (source.EnumAudioEndpoints(2, 1, out devices) != 0) return false;
            devices.GetCount(out int count);
            for (int i = 0; i < count; i++)
            {
                IMMDevice? device = null;
                object? manager = null;
                ISessions? sessions = null;
                try
                {
                    devices.Item(i, out device);
                    Guid id = typeof(ISessionManager).GUID;
                    if (device.Activate(ref id, CLSCTX_ALL, IntPtr.Zero, out manager) != 0) return false;
                    ((ISessionManager)manager).GetSessionEnumerator(out sessions);
                    sessions.GetCount(out int n);
                    for (int j = 0; j < n; j++)
                    {
                        object? session = null;
                        try
                        {
                            sessions.GetSession(j, out session);
                            var control = (IControl2)session;
                            control.GetState(out int state);
                            if (state != 1) continue;
                            if (control.GetProcessId(out int pid) != 0 || pid <= 0) return false;
                            active.Add(pid);
                        }
                        finally { Release(session); }
                    }
                }
                finally { Release(sessions); Release(manager); Release(device); }
            }
            return true;
        }
        catch { return false; }
        finally { Release(devices); Release(source); }
    }

    private static void Release(object? obj)
    {
        if (obj != null && Marshal.IsComObject(obj)) Marshal.ReleaseComObject(obj);
    }

    [ComImport, Guid("0BD7A1BE-7A1A-44DB-8397-CC5392387B5E"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface IDevices
    {
        void GetCount(out int count);
        void Item(int index, out IMMDevice device);
    }

    [ComImport, Guid("77AA99A0-1BD6-484F-8BC7-2C654C9A9B6F"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface ISessionManager
    {
        void GetAudioSessionControl();
        void GetSimpleAudioVolume();
        void GetSessionEnumerator(out ISessions sessions);
    }

    [ComImport, Guid("E2F5BB11-0570-40CA-ACDD-3AA01277DEE8"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface ISessions
    {
        void GetCount(out int count);
        void GetSession(int index, [MarshalAs(UnmanagedType.IUnknown)] out object session);
    }

    [ComImport, Guid("BFB7FF88-7239-4FC9-8FA2-07C950BE9C6D"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface IControl2
    {
        void GetState(out int state);
        void GetDisplayName();
        void SetDisplayName();
        void GetIconPath();
        void SetIconPath();
        void GetGroupingParam();
        void SetGroupingParam();
        void RegisterAudioSessionNotification();
        void UnregisterAudioSessionNotification();
        void GetSessionIdentifier();
        void GetSessionInstanceIdentifier();
        [PreserveSig] int GetProcessId(out int pid);
    }
}
