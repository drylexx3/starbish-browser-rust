//! Atajos de teclado de Starbish Browser: datos puros, sin dependencias.
//! Port de `src/lib/shortcuts.js`. El integrador (UI GTK4) implementa cada
//! `action`; esta lista es la fuente única para la página
//! starbish://shortcuts y para los tooltips. `keys` es la etiqueta visible;
//! `action` es el identificador estable.

pub const HISTORY_NOTE: &str = "Ctrl+H no abre ningún historial: Starbish es amnésico por diseño y no guarda historial de navegación. No hay nada que mostrar.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shortcut {
    pub keys: &'static str,
    pub action: &'static str,
    pub description: &'static str,
    pub group: &'static str,
}

pub const SHORTCUTS: &[Shortcut] = &[
    // Pestañas
    Shortcut { keys: "Ctrl+T", action: "new-tab", description: "Nueva pestaña", group: "Pestañas" },
    Shortcut { keys: "Ctrl+W", action: "close-tab", description: "Cerrar pestaña", group: "Pestañas" },
    Shortcut { keys: "Ctrl+Shift+T", action: "reopen-closed-tab", description: "Reabrir la última pestaña cerrada", group: "Pestañas" },
    Shortcut { keys: "Ctrl+Tab", action: "next-tab", description: "Pestaña siguiente", group: "Pestañas" },
    Shortcut { keys: "Ctrl+Shift+Tab", action: "previous-tab", description: "Pestaña anterior", group: "Pestañas" },
    Shortcut { keys: "Ctrl+PageDown", action: "next-tab-alt", description: "Pestaña siguiente", group: "Pestañas" },
    Shortcut { keys: "Ctrl+PageUp", action: "previous-tab-alt", description: "Pestaña anterior", group: "Pestañas" },
    Shortcut { keys: "Ctrl+1…9", action: "tab-by-index", description: "Ir a la pestaña 1 a 9 (9 = última pestaña)", group: "Pestañas" },
    // Navegación
    Shortcut { keys: "Alt+←", action: "back", description: "Atrás", group: "Navegación" },
    Shortcut { keys: "Alt+→", action: "forward", description: "Adelante", group: "Navegación" },
    Shortcut { keys: "Alt+Home", action: "home", description: "Ir a la página de inicio", group: "Navegación" },
    Shortcut { keys: "Ctrl+L", action: "focus-omnibox", description: "Ir a la barra de direcciones", group: "Navegación" },
    Shortcut { keys: "F6", action: "focus-omnibox-alt", description: "Ir a la barra de direcciones", group: "Navegación" },
    Shortcut { keys: "Ctrl+R", action: "reload", description: "Recargar la página", group: "Navegación" },
    Shortcut { keys: "F5", action: "reload-alt", description: "Recargar la página", group: "Navegación" },
    Shortcut { keys: "Esc", action: "escape", description: "Detener la carga o cerrar el panel abierto", group: "Navegación" },
    // Página
    Shortcut { keys: "Ctrl+F", action: "find-in-page", description: "Buscar en la página", group: "Página" },
    Shortcut { keys: "Ctrl++", action: "zoom-in", description: "Acercar (zoom +)", group: "Página" },
    Shortcut { keys: "Ctrl+-", action: "zoom-out", description: "Alejar (zoom −)", group: "Página" },
    Shortcut { keys: "Ctrl+0", action: "zoom-reset", description: "Zoom al 100 %", group: "Página" },
    // Marcadores y descargas
    Shortcut { keys: "Ctrl+D", action: "bookmark-page", description: "Guardar la página en marcadores", group: "Marcadores y descargas" },
    Shortcut { keys: "Ctrl+B", action: "open-bookmarks", description: "Abrir marcadores", group: "Marcadores y descargas" },
    Shortcut { keys: "Ctrl+Shift+B", action: "toggle-bookmarks-bar", description: "Mostrar u ocultar la barra de marcadores", group: "Marcadores y descargas" },
    Shortcut { keys: "Ctrl+J", action: "open-downloads", description: "Abrir descargas", group: "Marcadores y descargas" },
    // Privacidad y datos
    Shortcut { keys: "Ctrl+Shift+N", action: "new-identity", description: "Nueva Identidad: sesión limpia, sin cookies ni datos de sitios", group: "Privacidad y datos" },
    Shortcut { keys: "Ctrl+Shift+Delete", action: "clear-data", description: "Borrar datos de navegación de la sesión", group: "Privacidad y datos" },
    Shortcut { keys: "Ctrl+H", action: "no-history", description: "Sin historial: Starbish no guarda historial de navegación", group: "Privacidad y datos" },
    // Interfaz
    Shortcut { keys: "Ctrl+,", action: "open-settings", description: "Abrir ajustes", group: "Interfaz" },

];

/// Atajos agrupados por `group`, en orden de presentación (el de primera
/// aparición en SHORTCUTS).
pub fn groups() -> Vec<(&'static str, Vec<&'static Shortcut>)> {
    let mut out: Vec<(&'static str, Vec<&'static Shortcut>)> = Vec::new();
    for shortcut in SHORTCUTS {
        match out.iter_mut().find(|(group, _)| *group == shortcut.group) {
            Some((_, items)) => items.push(shortcut),
            None => out.push((shortcut.group, vec![shortcut])),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn sin_duplicados_y_con_forma_completa() {
        let keys: HashSet<_> = SHORTCUTS.iter().map(|s| s.keys).collect();
        assert_eq!(keys.len(), SHORTCUTS.len(), "keys duplicadas");
        let actions: HashSet<_> = SHORTCUTS.iter().map(|s| s.action).collect();
        assert_eq!(actions.len(), SHORTCUTS.len(), "actions duplicadas");
        for s in SHORTCUTS {
            for field in [s.keys, s.action, s.description, s.group] {
                assert!(!field.is_empty(), "{}.campo vacío", s.keys);
            }
        }
    }

    #[test]
    fn estan_todos_los_atajos_pedidos() {
        let keys: HashSet<_> = SHORTCUTS.iter().map(|s| s.keys).collect();
        for required in [
            "Ctrl+T", "Ctrl+W", "Ctrl+L", "Ctrl+F", "Ctrl+D", "Ctrl+R",
            "Ctrl+Tab", "Ctrl+Shift+Tab", "Ctrl+1…9", "Ctrl+Shift+T",
            "Ctrl+Shift+N", "Ctrl+J", "Ctrl+B", "Ctrl+,", "Ctrl+Shift+B",
            "Ctrl+Shift+Delete", "Alt+←", "Alt+→", "Alt+Home",
            "Ctrl+PageUp", "Ctrl+PageDown", "F5", "F6",
            "Ctrl++", "Ctrl+-", "Ctrl+0", "Esc", "Ctrl+H",
        ] {
            assert!(keys.contains(required), "falta {required}");
        }
        let action_of = |keys: &str| {
            SHORTCUTS.iter().find(|s| s.keys == keys).map(|s| s.action)
        };
        assert_eq!(action_of("Ctrl+J"), Some("open-downloads"));
        assert_eq!(action_of("Ctrl+Shift+N"), Some("new-identity"));
        assert_eq!(action_of("Ctrl+Shift+Delete"), Some("clear-data"));
        assert_eq!(action_of("Ctrl+,"), Some("open-settings"));
    }

    #[test]
    fn nota_ctrl_h_sin_historial_por_diseno_amnesico() {
        assert!(HISTORY_NOTE.contains("Ctrl+H"));
        assert!(HISTORY_NOTE.to_lowercase().contains("no guarda historial"));
        assert!(HISTORY_NOTE.contains("amnésico"));
        let entry = SHORTCUTS.iter().find(|s| s.keys == "Ctrl+H").expect("Ctrl+H");
        assert!(entry.description.to_lowercase().contains("sin historial"));
    }

    #[test]
    fn grupos_en_orden_de_presentacion() {
        let grouped = groups();
        let names: Vec<_> = grouped.iter().map(|(group, _)| *group).collect();
        assert_eq!(
            names,
            ["Pestañas", "Navegación", "Página", "Marcadores y descargas",
             "Privacidad y datos", "Interfaz"]
        );
        let total: usize = grouped.iter().map(|(_, items)| items.len()).sum();
        assert_eq!(total, SHORTCUTS.len());
        for (group, items) in &grouped {
            assert!(!items.is_empty(), "{group}");
            assert!(items.iter().all(|s| s.group == *group));
        }
    }
}
