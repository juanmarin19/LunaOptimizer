# LunaOptimizer 3.0 (Rust)

Reescritura completa de LunaOptimizer en Rust + egui (sin .NET, sin WebView2).
Un solo `.exe` autocontenido de ~8-10 MB, arranque instantáneo y sin runtime que instalar.

## Qué hace

| Pantalla | Qué hace |
| --- | --- |
| **Inicio** | Estado de RAM/disco/procesos y botón **Mejorar**: solo libera memoria RAM (no toca archivos). |
| **Procesos** | Apps con ventana, RAM y CPU; cierra con `WM_CLOSE` y, si no responde, con Job Object (sin hijos huérfanos). |
| **Limpieza** | Árbol estilo PC Manager con casillas: cachés de apps (Winapp2.ini embebido), temporales, miniaturas, sombreadores, Windows Update, WER, accesos recientes y papelera. |
| **Almacén** | Uso por unidad y papelera de reciclaje. |
| **Aplicaciones** | Programas instalados (registro) con búsqueda y desinstalación. |
| **Ajustes** | Tema claro/oscuro, cerrar a la bandeja, iniciar con Windows. |

Al cerrar, la app **queda en la bandeja del sistema** (cajón de iconos ocultos) y se
reabre con un clic en el icono o desde su menú contextual.

## Por qué es más rápido

- **Boost**: los working sets se recortan **en paralelo** (rayon) y las 4 etapas del
  kernel (`NtSetSystemInformation`) se ejecutan sin sleeps artificiales. ~0,3 s.
- **Limpieza**: Winapp2.ini se parsea una vez y los ~4.000 perfiles se escanean en
  paralelo con un pool de hilos. En un equipo típico: **1-2 GB en ~0,4 s**.
- Sin `GC.Collect`, sin WPF, sin XAML: binario nativo y memoria propia mínima.

## Compilar

Requisitos: Rust (toolchain `x86_64-pc-windows-gnu` o `-msvc`) y, si usás GNU,
MinGW-w64 (WinLibs) en el `PATH`.

```bash
cd rust
cargo build --release
# target/release/LunaOptimizer.exe  (pide administrador por el manifiesto)
```

Para desarrollo sin elevación: `LUNA_INVOKER=1 cargo build` usa `app-dev.manifest`.

## Diagnóstico

```bash
LunaOptimizer.exe --scan     # analiza y lista qué encontró, sin abrir la ventana
LunaOptimizer.exe --clean    # analiza y limpia todo lo seleccionado
LunaOptimizer.exe --tray     # arranca directo en la bandeja
LunaOptimizer.exe --tab clean
```

Logs en `%LOCALAPPDATA%\LunaOptimizer\luna.log`.

## Seguridad de borrado

Todo borrado pasa por `core/safety.rs`: nunca raíces de disco, `System32`, `WinSxS`,
drivers, carpetas de usuario (Documentos/Escritorio/…), el propio ejecutable,
enlaces simbólicos/junctions, ejecutables y binarios, ni archivos modificados en los
últimos 5 minutos. Además se excluyen datos personales de navegadores (historial,
cookies, sesiones, logins, favoritos).
