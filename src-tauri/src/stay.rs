//! The app's windows show the app and nothing else. Links are opened by the browser (`src/App.tsx`); should any text find
//! another way to lead a window to a site, that site would look like the app and could ask for the profile's password.

use tauri::plugin::{Builder, TauriPlugin};
use tauri::{Manager, Url, Wry};

pub fn plugin() -> TauriPlugin<Wry> {
    Builder::new("stay")
        .on_navigation(|view, url| {
            let dev = view
                .app_handle()
                .config()
                .build
                .dev_url
                .as_ref()
                .filter(|_| tauri::is_dev());
            let ours = is_ours(url, dev);
            if !ours {
                // Without the address: it may hold something private.
                log::warn!("a window was not let go to another site ({})", url.scheme());
            }
            ours
        })
        .build()
}

fn is_ours(url: &Url, dev: Option<&Url>) -> bool {
    match (url.scheme(), url.host_str()) {
        // Linux.
        ("tauri", Some("localhost")) => true,
        // Windows and Android.
        ("http" | "https", Some("tauri.localhost")) => url.port().is_none(),
        ("about", None) => url.as_str() == "about:blank",
        _ => dev.is_some_and(|d| d.origin() == url.origin()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_only_goes_to_the_app() {
        let url = |s: &str| Url::parse(s).unwrap();
        for ok in [
            "tauri://localhost/index.html#/reminder/a",
            "http://tauri.localhost/",
            "https://tauri.localhost/index.html",
            "about:blank",
        ] {
            assert!(is_ours(&url(ok), None), "{ok}");
        }
        for bad in [
            "https://example.com/",
            "http://tauri.localhost.example.com/",
            "http://tauri.localhost:8080/",
            "http://user@example.com/",
            "tauri://example.com/",
            "file:///etc/passwd",
            "data:text/html,x",
            "javascript:alert(1)",
            "http://127.0.0.1:1420/",
        ] {
            assert!(!is_ours(&url(bad), None), "{bad}");
        }
        let dev = url("http://127.0.0.1:1420");
        assert!(is_ours(
            &url("http://127.0.0.1:1420/index.html"),
            Some(&dev)
        ));
        assert!(!is_ours(&url("http://127.0.0.1:1421/"), Some(&dev)));
    }
}
