//! Tray icon: the app keeps running in the background so reminders fire even with the window closed.

use tauri::AppHandle;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

/// The icon name carries the version. On Linux the tray icon is handed to the panel as a `tray-icon-<id>-0.png` file
/// and KDE caches the image by that path, so under an unchanged name the old icon would survive an update.
const TRAY_ID: &str = concat!("main-tray-", env!("CARGO_PKG_VERSION"));

/// Tray icon: the logo on a transparent background, "W" at full width (the panel shows ~22–24 px); made by
/// `./Workflowice.sh app-icons`.
const TRAY_PNG: &[u8] = include_bytes!("../icons/tray.png");

pub fn tray_icon() -> tauri::Result<tauri::image::Image<'static>> {
    tauri::image::Image::from_bytes(TRAY_PNG)
}

/// In the current core language, which is already resolved even if the user hasn't chosen one yet.
fn labels() -> (&'static str, &'static str) {
    use crate::i18n::{Msg, current, t};
    let l = current();
    (t(l, Msg::TrayOpen), t(l, Msg::TrayQuit))
}

fn build_menu(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let (open, quit) = labels();
    let open = MenuItem::with_id(app, "open", open, true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", quit, true, None::<&str>)?;
    Menu::with_items(app, &[&open, &quit])
}

pub fn setup(app: &AppHandle) -> tauri::Result<()> {
    let menu = build_menu(app)?;
    let mut b = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip("Workflowice")
        .menu(&menu)
        .show_menu_on_left_click(false);
    match tray_icon() {
        Ok(icon) => b = b.icon(icon),
        Err(_) => {
            if let Some(icon) = app.default_window_icon() {
                b = b.icon(icon.clone());
            }
        }
    }
    b.on_menu_event(|app, e| match e.id.as_ref() {
        "open" => crate::window::show_main(app),
        "quit" => crate::quit::request(app),
        _ => {}
    })
    .on_tray_icon_event(|tray, e| {
        if let TrayIconEvent::Click {
            button: MouseButton::Left,
            button_state: MouseButtonState::Up,
            ..
        } = e
        {
            crate::window::show_main(tray.app_handle());
        }
    })
    .build(app)?;
    Ok(())
}

pub fn refresh_labels(app: &AppHandle) {
    if let (Some(tray), Ok(menu)) = (app.tray_by_id(TRAY_ID), build_menu(app)) {
        let _ = tray.set_menu(Some(menu));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn menu_follows_the_system_language_until_one_is_chosen() {
        use crate::i18n::{Lang, Msg, set_current_code, t};
        for (sys, l) in [
            ("de_DE.UTF-8", Lang::De),
            ("pl_PL.UTF-8", Lang::En),
            ("uk_UA.UTF-8", Lang::Uk),
        ] {
            set_current_code("", Some(sys));
            assert_eq!(super::labels(), (t(l, Msg::TrayOpen), t(l, Msg::TrayQuit)));
        }
    }

    #[test]
    fn tray_icon_is_the_logo_full_width_on_a_transparent_background() {
        let img = super::tray_icon().expect("tray icon must decode");
        assert_eq!((img.width(), img.height()), (64, 64));
        let alpha = |x: u32, y: u32| img.rgba()[((y * 64 + x) * 4 + 3) as usize];
        assert!(
            [(0, 0), (63, 0), (0, 63), (63, 63)]
                .iter()
                .all(|&(x, y)| alpha(x, y) == 0),
            "no backing under the logo"
        );
        let wide = (0..64)
            .filter(|&x| (0..64).any(|y| alpha(x, y) > 128))
            .count();
        assert!(
            wide >= 60,
            "\"W\" must take the full width, but takes {wide} px"
        );
    }

    #[test]
    fn tray_icon_name_changes_with_every_version() {
        assert_eq!(super::TRAY_ID, format!("main-tray-{}", crate::APP_VERSION));
    }

    /// The KDE window frame and taskbar take the icon from `Icon=` in the `.desktop` file and cache it by name for the
    /// whole session: with a versioned name the new logo shows right after an update.
    #[test]
    fn desktop_icon_name_changes_with_every_version() {
        let name = format!("Workflowice-{}", env!("CARGO_PKG_VERSION"));
        let desktop = include_str!("../packaging/linux/Workflowice.desktop");
        assert!(
            desktop.lines().any(|l| l == format!("Icon={name}")),
            "Icon= in the .desktop template — {name}"
        );
        let conf: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        // AppImage uses the same template and needs icons under the same name, otherwise linuxdeploy fails.
        for kind in ["deb", "rpm", "appimage"] {
            let linux = &conf["bundle"]["linux"][kind];
            if kind != "appimage" {
                assert_eq!(
                    linux["desktopTemplate"], "packaging/linux/Workflowice.desktop",
                    "{kind}"
                );
            }
            let files = linux["files"].as_object().unwrap();
            for size in ["32x32", "128x128", "256x256", "512x512"] {
                assert!(
                    files.contains_key(&format!("/usr/share/icons/hicolor/{size}/apps/{name}.png")),
                    "{kind} {size}"
                );
            }
        }
    }
}
