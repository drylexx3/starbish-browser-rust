# Starbish Browser — Rust

Navegador de privacidad de escritorio con identidad orca, reescrito en
**Rust de verdad**: toda la interfaz y la lógica de Starbish son Rust
(GTK4 nativo). El motor que renderiza las páginas web es **WebKitGTK 6**,
el mismo papel que Chromium cumplía en la versión Electron, sin Electron
y sin un frontend HTML/JS disfrazado. Las páginas internas (inicio,
resultados, ajustes, marcadores, atajos, error) son widgets GTK nativos
construidos en Rust, no páginas web.

Versión 1.8.0, paridad de funciones con la 1.8 de Electron. Licencia
GPL-3.0 (ver `LICENSE`).

## Qué hace

- **Sesión amnésica**: la navegación corre en una sesión de red efímera
  de WebKit. Sin historial; cookies, caché y datos de sitios se olvidan
  al cerrar. Solo persisten tus marcadores y ajustes, porque tú los
  guardaste. ITP activado, cookies de terceros rechazadas, credenciales
  persistentes apagadas, permisos (cámara, micrófono, ubicación,
  notificaciones) nunca concedidos en silencio.
- **Escudo**: bloqueo real de anuncios y rastreadores compilado en el
  filtro de contenido de WebKit, con 221 dominios semilla embebidos y
  descarga de EasyList + EasyPrivacy (con caché local y fallback a la
  semilla si no hay red). Contador total/anuncios/rastreo, pausa por
  sitio solo pa' la sesión. Sin excepciones pagadas.
- **Buscador Starbish propio**: buscar nunca te lleva a bing.com. La
  página de resultados es Starbish (`starbish://search`), con
  Todo/Imágenes/Noticias/Videos, filtros de tiempo, sugerencias,
  paginación y resaltado. Bing es solo el motor detrás, consultado desde
  Rust sin API key; los enlaces van directo a los sitios. Honesto: Bing
  recibe tu búsqueda con tu IP, como cualquier buscador.
- **Pestañas completas**: crear, cerrar, duplicar, fijar, arrastrar,
  cerrar otras/a la derecha, reabrir cerrada, favicon, título, spinner,
  28 atajos de teclado (página `starbish://shortcuts`).
- **Navegación real**: omnibox URL o búsqueda con bloqueo de esquemas
  peligrosos, indicador de seguridad, menú contextual (incluye buscar la
  selección en Starbish), página de error con reintento, buscar en
  página con conteo, zoom, descargas con progreso/abrir/carpeta/copiar
  enlace/reintentar.
- **Ajustes y marcadores internos**: página de inicio, zoom por defecto,
  barra de marcadores, escudo, privacidad, gestor de marcadores con
  búsqueda/renombrar/borrar.
- **Microsoft Rewards opcional, apagado por defecto**: recompensa o
  anonimato, las dos no van juntas. Si lo activas, inicias sesión en la
  página real de Microsoft dentro de un contexto persistente aislado
  (Starbish nunca ve tu contraseña) y las búsquedas llevan las cookies
  de tu cuenta pa' que Microsoft acredite puntos, sin salir de la página
  Starbish. Estado y puntos se muestran solo si se leen sin ambigüedad.
  Cerrar sesión borra el contexto entero; Borrar datos también lo
  incluye; Nueva Identidad no lo toca.

## Correrlo en tu Linux

Dependencias del sistema (Debian/Ubuntu):

```sh
sudo apt install libgtk-4-1 libwebkitgtk-6.0-4 librsvg2-2 libsoup-3.0-0
```

Con el `.deb` de `dist/`:

```sh
sudo apt install ./starbish-browser_1.8.0_amd64.deb
starbish-browser
```

O el binario suelto de `dist/starbish-browser` (necesita las mismas
librerías del sistema; no es un binario estático).

Compilar desde el código:

```sh
sudo apt install build-essential pkg-config libgtk-4-dev libwebkitgtk-6.0-dev libsoup-3.0-dev librsvg2-dev libssl-dev
cargo build --release
cargo test
./target/release/starbish-browser
```

## Datos

- Marcadores y ajustes: `~/.config/starbish-browser-rust/store.json`
- Caché de listas del escudo y filtros compilados:
  `~/.cache/starbish-browser-rust/`
- Sesión Rewards (solo si la activas):
  `~/.local/share/starbish-browser-rust/rewards/`
- Descargas: `~/Downloads`

## Límites honestos frente a Electron

Ver `docs/ARCHITECTURE.md` pa' el detalle. En corto: WebKitGTK usa el
resolver DNS del sistema (sin el DoH Mullvad/Quad9 que Electron
configuraba), no hay API pa' inyectar cabeceras DNT/GPC en cada petición,
WebRTC queda activo con permiso de cámara/micrófono gated pero sin la
política anti-fuga de IP de Chromium, y el contador del escudo cuenta
recursos detectados/clasificados porque WebKit bloquea sin reportar
cada bloqueo. El buscador sin API key depende de que Bing no bloquee ni
cambie su HTML; si pasa, Starbish muestra error con reintento, nunca
resultados inventados ni redirección silenciosa a bing.com.
