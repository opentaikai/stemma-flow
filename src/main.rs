use std::error::Error;

use eframe::egui;

use stemma_flow::app::StemmaApp;
use stemma_flow::gui::window::TreeWindow;

#[cfg(target_os = "linux")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LinuxBackend {
    X11,
    Wayland,
}

#[cfg(target_os = "linux")]
fn has_wayland_display() -> bool {
    ["WAYLAND_DISPLAY", "WAYLAND_SOCKET"]
        .iter()
        .any(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty()))
}

#[cfg(target_os = "linux")]
fn choose_backend(
    override_value: Option<&str>,
    session_type: Option<&str>,
    wayland_display: bool,
) -> LinuxBackend {
    match override_value {
        Some("x11") => LinuxBackend::X11,
        Some("wayland") => LinuxBackend::Wayland,
        _ => match session_type {
            Some("x11") => LinuxBackend::X11,
            Some("wayland") => LinuxBackend::Wayland,
            _ if wayland_display => LinuxBackend::Wayland,
            _ => LinuxBackend::X11,
        },
    }
}

#[cfg(target_os = "linux")]
fn requested_backend() -> LinuxBackend {
    let override_value = std::env::var("STEMMA_FLOW_BACKEND").ok();
    let session_type = std::env::var("XDG_SESSION_TYPE").ok();
    choose_backend(
        override_value.as_deref(),
        session_type.as_deref(),
        has_wayland_display(),
    )
}

/// winit unwraps a failed runtime library load and aborts with a raw panic.
/// Check the libraries for the selected backend so the user gets an
/// actionable message instead.
#[cfg(target_os = "linux")]
fn check_desktop_libraries(backend: LinuxBackend) -> Result<(), String> {
    if xkbcommon_dl::xkbcommon_option().is_none() {
        return Err(
            "Stemma Flow needs libxkbcommon.so.0, but it could not be loaded.\n\
Install it with your package manager, for example:\n\
  Debian/Ubuntu: sudo apt install libxkbcommon0\n\
  Fedora:        sudo dnf install libxkbcommon\n\
NixOS: enable programs.nix-ld or build from source."
                .to_string(),
        );
    }
    match backend {
        LinuxBackend::X11 => {
            if xkbcommon_dl::x11::xkbcommon_x11_option().is_none() {
                return Err(
                    "Stemma Flow needs libxkbcommon-x11.so.0 for X11, but it could not be loaded.\n\
Install it with your package manager, for example:\n\
  Debian/Ubuntu: sudo apt install libxkbcommon-x11-0\n\
  Fedora:        sudo dnf install libxkbcommon-x11"
                        .to_string(),
                );
            }
        }
        LinuxBackend::Wayland => {
            if !wayland_sys::client::is_lib_available() || !wayland_sys::egl::is_lib_available() {
                return Err(
                    "Stemma Flow needs libwayland-client.so.0 and libwayland-egl.so.1, but at least one could not be loaded.\n\
Install the Wayland runtime libraries with your package manager, for example:\n\
  Debian/Ubuntu: sudo apt install libwayland-client0 libwayland-egl1\n\
Set STEMMA_FLOW_BACKEND=x11 to use X11 instead."
                        .to_string(),
                );
            }
        }
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    #[cfg(target_os = "linux")]
    let backend = requested_backend();
    #[cfg(target_os = "linux")]
    if let Err(message) = check_desktop_libraries(backend) {
        eprintln!("{message}");
        std::process::exit(1);
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Stemma Flow")
            .with_inner_size([1200.0, 800.0]),
        #[cfg(target_os = "linux")]
        event_loop_builder: Some(Box::new(move |builder| match backend {
            LinuxBackend::X11 => {
                use winit::platform::x11::EventLoopBuilderExtX11;
                let _ = builder.with_x11();
            }
            LinuxBackend::Wayland => {
                use winit::platform::wayland::EventLoopBuilderExtWayland;
                let _ = builder.with_wayland();
            }
        })),
        ..Default::default()
    };
    eframe::run_native(
        "Stemma Flow",
        options,
        Box::new(|cc| {
            egui_extras::install_image_loaders(&cc.egui_ctx);
            let app = StemmaApp::new();
            Ok(Box::new(TreeWindow::new(app, cc.storage)))
        }),
    )?;
    Ok(())
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn backend_selection_follows_override_then_session() {
        assert_eq!(
            choose_backend(Some("x11"), Some("wayland"), true),
            LinuxBackend::X11
        );
        assert_eq!(
            choose_backend(Some("wayland"), Some("x11"), false),
            LinuxBackend::Wayland
        );
        assert_eq!(choose_backend(None, Some("x11"), true), LinuxBackend::X11);
        assert_eq!(
            choose_backend(None, Some("wayland"), false),
            LinuxBackend::Wayland
        );
        assert_eq!(choose_backend(None, None, true), LinuxBackend::Wayland);
        assert_eq!(choose_backend(None, None, false), LinuxBackend::X11);
        assert_eq!(
            choose_backend(Some("other"), Some("x11"), true),
            LinuxBackend::X11
        );
    }
}
