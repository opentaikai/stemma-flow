use std::error::Error;

use eframe::egui;

use stemma_flow::app::StemmaApp;
use stemma_flow::gui::window::TreeWindow;

#[cfg(target_os = "linux")]
fn has_wayland_display() -> bool {
    ["WAYLAND_DISPLAY", "WAYLAND_SOCKET"]
        .iter()
        .any(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty()))
}

/// winit unwraps a failed `libxkbcommon` load and aborts with a raw panic.
/// Check the runtime libraries first so the user gets an actionable message.
#[cfg(target_os = "linux")]
fn check_desktop_libraries() -> Result<(), String> {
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
    if !has_wayland_display() && xkbcommon_dl::x11::xkbcommon_x11_option().is_none() {
        return Err(
            "Stemma Flow needs libxkbcommon-x11.so.0 for X11, but it could not be loaded.\n\
Install it with your package manager, for example:\n\
  Debian/Ubuntu: sudo apt install libxkbcommon-x11-0\n\
  Fedora:        sudo dnf install libxkbcommon-x11"
                .to_string(),
        );
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    #[cfg(target_os = "linux")]
    if let Err(message) = check_desktop_libraries() {
        eprintln!("{message}");
        std::process::exit(1);
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Stemma Flow")
            .with_inner_size([1200.0, 800.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Stemma Flow",
        options,
        Box::new(|cc| {
            egui_material_icons::initialize(&cc.egui_ctx);
            let app = StemmaApp::new();
            Ok(Box::new(TreeWindow::new(app, cc.storage)))
        }),
    )?;
    Ok(())
}
