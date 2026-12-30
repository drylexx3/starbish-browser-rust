# Arquitectura — Starbish Browser en Rust

Daniel pidió: "No quiero electrón, quiero todo rust pero que se mantenga
igual a como me lo estás presentando y todo lo que puede hacer". Esta es
la ruta elegida y por qué, con honestidad total sobre qué es Rust, qué
es motor web y qué queda en otro lenguaje.

## Ruta elegida: UI Rust nativa (GTK4) + WebKitGTK 6

- **Toda la aplicación Starbish es Rust**: ventana, pestañas, omnibox,
  paneles, páginas internas (inicio, resultados, ajustes, marcadores,
  atajos, error), buscador, escudo, descargas, atajos, Rewards. Las
  páginas internas son widgets GTK nativos, no HTML.
- **WebKitGTK 6 es el motor de páginas web**, el mismo papel que
  Chromium en Electron. El JavaScript que corre dentro de WebKit es el
  de las páginas que visitas, como en cualquier navegador; no es código
  de Starbish.
- **La hoja de estilos GTK** (`src/style.rs`) es solo la capa de tokens
  de diseño (colores, radios, espaciado de `docs/DESIGN.md`). No hay
  lógica ni estructura de UI en CSS, y no hay ningún archivo HTML/JS de
  Starbish en el proyecto.
- Los iconos y la marca son SVG propios embebidos, rasterizados con
  librsvg.

## Rutas evaluadas y descartadas

- **Tauri v2**: núcleo Rust, pero la UI sería HTML/JS en un WebView.
  Eso es exactamente el "frontend disfrazado" que Daniel rechazó.
- **egui/eframe, iced, Slint + webview embebido**: UI Rust sí, pero
  incrustar un motor web real con pestañas múltiples, descargas,
  permisos, find, menú contextual y sesiones separadas dentro de esos
  event loops es frágil en esta VM y perdería funciones esenciales de
  navegador. GTK4 + WebKitGTK da esas primitivas reales y compiló y
  renderizó aquí.
- **Servo / CEF**: Servo aún no es un motor de navegador diario
  completo; CEF arrastraría Chromium entero con bindings pesados. Ninguno
  mantenía el aspecto y las funciones con la misma fiabilidad.

## Módulos

| Archivo | Qué corre ahí |
| --- | --- |
| `src/main.rs` | Ventana, pestañas, navegación, omnibox/sugerencias, find, zoom, paneles (menú/escudo/descargas/pestaña), permisos, diálogos, descargas, identidad/datos, Rewards (sesión y estado) |
| `src/pages.rs` | Páginas internas nativas: inicio, resultados, ajustes, marcadores, atajos, error |
| `src/search.rs` | Motor de búsqueda: URLs Bing, parser HTML (web/imágenes/noticias/videos), sugerencias, resaltado, caché/retry/timeout, enlaces directos |
| `src/shield.rs` | Escudo: semilla de 221 dominios, parser EasyList/EasyPrivacy, clasificación anuncio/rastreador, JSON de filtro de contenido WebKit |
| `src/url.rs` | Omnibox, esquemas seguros, estado de seguridad, zoom |
| `src/store.rs` | Marcadores y ajustes persistentes (JSON, escritura atómica) |
| `src/rewards.rs` | Estado Rewards, cookies de autenticación, parser de puntos sin inventar |
| `src/shortcuts.rs` | Los 28 atajos y su página |
| `src/style.rs` | Tokens de diseño como CSS de GTK |
| `src/icons.rs` | Iconos SVG propios embebidos |

## Sesiones y privacidad: qué garantiza WebKit y qué no

- La navegación usa `NetworkSession` **efímera** de WebKit: cookies,
  caché y datos de sitios viven solo en memoria de la sesión y se
  olvidan al cerrar la app o con Nueva Identidad (que reemplaza la
  sesión y cierra las pestañas viejas). No hay historial: Ctrl+H explica
  por qué.
- Solo persisten marcadores y ajustes en
  `~/.config/starbish-browser-rust/store.json`.
- ITP activado, política de cookies sin terceros, almacenamiento
  persistente de credenciales apagado, caché de páginas apagada,
  prefetch DNS apagado, JavaScript no puede abrir ventanas solo.
- Permisos de cámara/micrófono, ubicación, notificaciones e info de
  dispositivo se preguntan con diálogo nativo y se recuerdan solo pa'
  la sesión. Tipos de permiso desconocidos se deniegan.
- **Rewards** es la única excepción y es opt-in: sesión persistente
  separada en `~/.local/share/starbish-browser-rust/rewards/`, apagada
  por defecto y sin crear hasta que la activas. El login es la página
  real de Microsoft; Starbish nunca ve la contraseña. Con sesión
  iniciada, búsqueda y sugerencias llevan la cabecera Cookie de la
  cuenta; la caché separa resultados anónimos de Rewards. Cerrar sesión
  y Borrar datos borran el contexto y cierran sus pestañas; Nueva
  Identidad no lo toca. Puntos solo si se leen sin ambigüedad de
  rewards.bing.com; si no, solo "sesión iniciada".
- El sandbox de WebKit queda **activado** en uso normal. Solo pa' las
  capturas bajo Xvfb en la VM de desarrollo se desactivó con variables
  de entorno, porque bubblewrap no puede correr ahí; eso no es la
  configuración del usuario.

## Escudo

El bloqueo real lo hace el filtro de contenido compilado de WebKit
(reglas estilo Safari generadas en Rust desde la semilla + EasyList/
EasyPrivacy, tope 50 000 reglas, semilla primero). Pausar por sitio
recompila el filtro con excepciones `ignore-previous-rules` pa' ese
dominio, solo en sesión.

Honestidad del contador: WebKit bloquea sin reportar qué bloqueó. El
contador total/anuncios/rastreo cuenta recursos que Starbish observa
cargar y clasifica como anuncio/rastreador en Rust. Es una cuenta real
de recursos detectados, no un reporte de bloqueos de WebKit.

En la VM de desarrollo la descarga de EasyList/EasyPrivacy se cortó por
el proxy de esa máquina y quedó activa la semilla de 221 dominios con
fallback a caché; en una red normal las listas se descargan y cachean.

## Buscador

`starbish://search` es una página nativa. Rust consulta Bing por HTTPS
(ureq con TLS del sistema) y parsea el HTML con scraper: Todo, Imágenes,
Noticias y Videos, filtros de tiempo reales, sugerencias, paginación,
resaltado sin acentos, caché de sesión de 5 minutos, timeout y
reintentos con backoff. Los enlaces de redirección de Bing se
desenvuelven pa' ir directo al sitio. Sin API key: si Bing bloquea o
cambia su HTML, se muestra error con reintento, nunca resultados
inventados ni salida a bing.com. Bing recibe la búsqueda con tu IP; con
Rewards activo y sesión iniciada, también con tu cuenta.

## Límites reales frente a la 1.8 Electron

- **DNS cifrado**: Electron configuraba DoH (Mullvad/Quad9). WebKitGTK
  usa el resolver del sistema y no expone una API equivalente de DoH.
  La versión Rust **no** afirma DNS cifrado; si tu sistema ya usa DoH,
  lo hereda.
- **DNT/GPC**: Electron enviaba `DNT: 1` y `Sec-GPC: 1`. No hay API de
  WebKitGTK pa' inyectar esas cabeceras en cada petición; no se envían.
- **WebRTC**: activo, con cámara/micrófono gated por permiso, pero sin
  la política anti-fuga de IP de Chromium. Una página con permiso de
  medios podría ver IPs locales vía ICE.
- **Permiso de portapapeles**: el tipo no está expuesto en el binding
  webkit6 usado; permisos desconocidos se deniegan, incluido ese.
- **Contador del escudo**: recursos detectados/clasificados, no
  bloqueos reportados por WebKit (ver arriba).
- **Sin verificar hasta probarlo en la máquina de Daniel**: navegación
  externa sostenida, conteo del escudo en páginas cargadas de anuncios,
  descargas reales, diálogos de permisos, login Rewards y si Microsoft
  acredita los puntos de búsquedas hechas desde Starbish. En la VM sí se
  verificó: inicio/resultados/imágenes/ajustes/marcadores renderizados,
  búsqueda en vivo con resultados y miniaturas reales, y carga de una
  página HTTPS real.
