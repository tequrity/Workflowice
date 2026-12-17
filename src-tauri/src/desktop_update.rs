//! Desktop app updates via the sync server, or from GitHub if the user allowed it (`github_update.rs`): like the APK for the phone, but with a package for each installation type
//! (AppImage, .deb, .rpm, .msi). The official Tauri updater verifies the signature against the public key built into
//! the app (`plugins.updater.pubkey` in tauri.conf.json) and installs the package. Requests go the same way sync does:
//! only the pinned root, the addresses from the connection string and the device token.

use crate::tr;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tauri_plugin_updater::UpdaterExt;

use crate::error::{AppError, AppResult};
use crate::github_update::{self, Github};
use crate::store::settings;
use crate::sync::engine::{self, Db};
use crate::sync::net::tls_config;
use crate::sync_runtime::AppDb;

/// The kind of package this app was installed from, as the server names it (`{{target}}-{{arch}}-{{bundle_type}}`).
/// `None` if the app cannot update itself (portable zip on Windows, running from the build folder).
pub fn installed_kind() -> Option<&'static str> {
    kind_of(
        std::env::consts::OS,
        std::env::consts::ARCH,
        tauri::utils::platform::bundle_type()?,
    )
}

pub fn kind_of(os: &str, arch: &str, b: tauri::utils::config::BundleType) -> Option<&'static str> {
    use tauri::utils::config::BundleType as B;
    if arch != "x86_64" {
        return None;
    }
    match (os, b) {
        ("linux", B::AppImage) => Some("linux-x86_64-appimage"),
        ("linux", B::Deb) => Some("linux-x86_64-deb"),
        ("linux", B::Rpm) => Some("linux-x86_64-rpm"),
        ("windows", B::Msi) => Some("windows-x86_64-msi"),
        _ => None,
    }
}

/// Which package to ask about, so that an app that can't update itself can at least say that a new version is out.
fn version_kind() -> &'static str {
    if cfg!(windows) {
        "windows-x86_64-msi"
    } else {
        "linux-x86_64-appimage"
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopUpdateView {
    pub version: String,
    /// `false` means the update button won't work (portable version): only notify.
    pub installable: bool,
    /// This version was already being installed, yet the old one is still running: on Windows the app closes before the
    /// installer asks for permission, so a refusal there can be reported only now.
    pub tried: bool,
}

/// Setting (local to the device): the version whose installation was started last.
const TRIED_SETTING: &str = "updateTried";

fn set_tried(app: &AppHandle, version: Option<&str>) -> AppResult<()> {
    AppDb(app.clone()).with(|c, _, _| settings::set(c, TRIED_SETTING, &version.into()))
}

fn was_tried(app: &AppHandle, version: &str) -> bool {
    AppDb(app.clone())
        .with(|c, _, _| settings::get(c, TRIED_SETTING))
        .is_ok_and(|v| v.is_some_and(|v| v.as_str() == Some(version)))
}

/// Arguments for the Windows installer (ignored elsewhere): its log goes next to ours, otherwise the reason of a failed
/// installation is nowhere.
fn installer_args<R: tauri::Runtime>(app: &AppHandle<R>) -> Vec<String> {
    let Ok(dir) = crate::log_dir(app) else {
        return vec![];
    };
    vec![
        "/l*".into(),
        format!("\"{}\"", dir.join("installer.log").display()),
    ]
}

/// Where a newer version was found.
enum Source {
    Sync(Box<engine::Conf>),
    Github(Github),
}

/// The sync server first; GitHub only if the server has nothing newer or doesn't answer.
async fn find(app: &AppHandle, kind: &str) -> AppResult<Option<(String, Source)>> {
    let current = app.package_info().version.to_string();
    let db = AppDb(app.clone());
    let own = engine::desktop_update(&db, kind, &current).await;
    if let Ok(Some((rel, conf))) = own {
        return Ok(Some((rel.version, Source::Sync(Box::new(conf)))));
    }
    let Some(g) = db.with(|c, _, _| github_update::source(c))? else {
        return own.map(|_| None);
    };
    let version = g.desktop(kind, &current).await?;
    Ok(version.map(|v| (v, Source::Github(g))))
}

#[tauri::command]
pub async fn desktop_update_check(app: AppHandle) -> AppResult<Option<DesktopUpdateView>> {
    let kind = installed_kind();
    let found = find(&app, kind.unwrap_or(version_kind())).await?;
    Ok(found.map(|(version, _)| DesktopUpdateView {
        tried: was_tried(&app, &version),
        version,
        installable: kind.is_some(),
    }))
}

#[derive(Clone, Serialize)]
struct Progress {
    done: u64,
    total: Option<u64>,
}

/// Downloads the update, verifies the signature, installs it and restarts. The descriptor is re-read right here, so the
/// page can't slip in a different file or an older version.
#[tauri::command]
pub async fn desktop_update_install(app: AppHandle) -> AppResult<()> {
    let kind = installed_kind().ok_or_else(|| AppError::Invalid(tr!(PortableNoSelfUpdate)))?;
    let newer = || AppError::NotFound(tr!(WhatNewerVersion));
    let (_, source) = find(&app, kind).await?.ok_or_else(newer)?;
    let updater = match &source {
        Source::Sync(conf) => updater(&app, conf, kind)?,
        Source::Github(g) => github_updater(&app, g, kind)?,
    };
    let update = updater
        .check()
        .await
        .map_err(update_err)?
        .ok_or_else(newer)?;
    let ev = app.clone();
    let progress = move |done, total| {
        let _ = ev.emit("desktop-update-progress", Progress { done, total });
    };
    // The package comes only from the source itself, not from the address in the descriptor: a server behind a gateway
    // sees the container's internal address and would write that.
    let bytes = match &source {
        Source::Sync(conf) => {
            engine::net_of(conf)?
                .desktop_package(kind, progress)
                .await?
        }
        Source::Github(g) if g.owns(&update.download_url) => {
            g.download(update.download_url.clone(), progress).await?
        }
        Source::Github(_) => return Err(AppError::Conflict(tr!(UpdateMismatchServer))),
    };
    set_tried(&app, Some(&update.version))?;
    // Verifies the signature first. On Windows it doesn't return: the app exits and the installer takes over.
    if let Err(e) = update.install(bytes) {
        let _ = set_tried(&app, None);
        return Err(update_err(e));
    }
    log::info!("program updated to {}, restarting", update.version);
    if relaunch_keeping_profile(&app) {
        crate::quit::now(&app);
        return Ok(());
    }
    app.restart();
}

/// Starts the new version with the same profile open (the key is passed through a pipe). `false` means no profile is
/// open or the launch failed: do a regular restart to the sign-in screen.
fn relaunch_keeping_profile(app: &AppHandle) -> bool {
    use tauri::Manager;
    let st = app.state::<crate::state::AppState>();
    let Ok((id, key)) = st.with(|s| Ok((s.meta.id.clone(), s.key.clone()))) else {
        return false;
    };
    let Ok(bin) = tauri::process::current_binary(&app.env()) else {
        return false;
    };
    match crate::relaunch::spawn(&bin, &id, &key) {
        Ok(()) => true,
        Err(e) => {
            log::warn!("relaunch with profile failed: {e}");
            false
        }
    }
}

/// Updater that connects the same way as this profile's sync.
pub fn updater<R: tauri::Runtime>(
    app: &AppHandle<R>,
    conf: &engine::Conf,
    kind: &str,
) -> AppResult<tauri_plugin_updater::Updater> {
    let n = engine::net_of(conf)?;
    let token = n.token().unwrap_or_default().to_string();
    let endpoint = n
        .desktop_endpoint(kind)
        .parse()
        .map_err(|e| AppError::Other(tr!(UpdateUrl, e = e)))?;
    let tls = tls_config(&conf.server.ca_der()?)?;
    let (host, addrs) = (conf.server.h.clone(), conf.server.addrs());
    app.updater_builder()
        .installer_args(installer_args(app))
        .endpoints(vec![endpoint])
        .map_err(|e| AppError::Other(e.to_string().into()))?
        .header("Authorization", format!("Bearer {token}"))
        .map_err(|e| AppError::Other(e.to_string().into()))?
        .configure_client(move |b| {
            b.use_preconfigured_tls(tls.clone())
                .resolve_to_addrs(&host, &addrs)
                .https_only(true)
                .connect_timeout(Duration::from_secs(10))
        })
        .timeout(Duration::from_secs(30 * 60))
        .build()
        .map_err(|e| AppError::Other(e.to_string().into()))
}

/// Updater for GitHub releases: `latest.json` lists every package kind.
pub fn github_updater<R: tauri::Runtime>(
    app: &AppHandle<R>,
    g: &Github,
    kind: &str,
) -> AppResult<tauri_plugin_updater::Updater> {
    let other = |e: tauri_plugin_updater::Error| AppError::Other(e.to_string().into());
    let endpoint = g
        .endpoint()
        .parse()
        .map_err(|e| AppError::Other(tr!(UpdateUrl, e = e)))?;
    app.updater_builder()
        .installer_args(installer_args(app))
        .target(kind)
        .endpoints(vec![endpoint])
        .map_err(other)?
        .configure_client(g.configure()?)
        .timeout(Duration::from_secs(30 * 60))
        .build()
        .map_err(other)
}

/// The version in the update descriptor must match the one the package was signed for (`desktop publish` signs with
/// `--app-version`). Otherwise a compromised server could offer an old signed package under a new version number and
/// roll the app back to a version with known flaws. The updater compares them after verifying the signature over that
/// comment; `plugins.updater.requireSignedVersion` in tauri.conf.json makes it refuse a signature without a version.
pub fn update_err(e: tauri_plugin_updater::Error) -> AppError {
    use tauri_plugin_updater::Error as E;
    if let E::SignedVersionMismatch { announced, .. } = &e {
        return AppError::Conflict(tr!(UpdateVersionMismatch, version = announced));
    }
    let m = e.to_string();
    if m.to_lowercase().contains("signature") {
        AppError::Conflict(tr!(UpdateSignatureMismatch))
    } else {
        AppError::Other(tr!(UpdateFailed, m = m))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tauri::utils::config::BundleType as B;

    /// The shipped configuration, not a test one: the rollback check must be enabled in released builds.
    #[test]
    fn the_program_accepts_only_packages_signed_for_a_named_version() {
        let conf: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        assert_eq!(conf["plugins"]["updater"]["requireSignedVersion"], true);
    }

    #[test]
    fn the_package_kind_names_match_the_server() {
        assert_eq!(
            kind_of("linux", "x86_64", B::AppImage),
            Some("linux-x86_64-appimage")
        );
        assert_eq!(kind_of("linux", "x86_64", B::Deb), Some("linux-x86_64-deb"));
        assert_eq!(kind_of("linux", "x86_64", B::Rpm), Some("linux-x86_64-rpm"));
        assert_eq!(
            kind_of("windows", "x86_64", B::Msi),
            Some("windows-x86_64-msi")
        );
        for k in [
            "linux-x86_64-appimage",
            "linux-x86_64-deb",
            "linux-x86_64-rpm",
            "windows-x86_64-msi",
        ] {
            assert!(workflowice_sync::apps::DESKTOP_KINDS.contains(&k), "{k}");
        }
    }

    #[test]
    fn other_installers_and_architectures_do_not_update_themselves() {
        assert_eq!(kind_of("windows", "x86_64", B::Nsis), None);
        assert_eq!(kind_of("linux", "aarch64", B::Deb), None);
    }
}
