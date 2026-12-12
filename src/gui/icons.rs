//! Bundled Material Symbols icons used by the toolbar.
//!
//! The SVGs are white so egui can tint them with the active theme color.

use egui::Image;

pub(crate) fn chevron_left() -> Image<'static> {
    Image::new(egui::include_image!("../../assets/icons/chevron_left.svg"))
}

pub(crate) fn chevron_right() -> Image<'static> {
    Image::new(egui::include_image!("../../assets/icons/chevron_right.svg"))
}

pub(crate) fn star_outline() -> Image<'static> {
    Image::new(egui::include_image!("../../assets/icons/star_outline.svg"))
}

pub(crate) fn star_filled() -> Image<'static> {
    Image::new(egui::include_image!("../../assets/icons/star_filled.svg"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn svg_icons_parse_and_rasterize() {
        for bytes in [
            &include_bytes!("../../assets/icons/chevron_left.svg")[..],
            &include_bytes!("../../assets/icons/chevron_right.svg")[..],
            &include_bytes!("../../assets/icons/star_outline.svg")[..],
            &include_bytes!("../../assets/icons/star_filled.svg")[..],
        ] {
            let image = egui_extras::image::load_svg_bytes(bytes, &Default::default())
                .expect("bundled icon SVG parses");
            assert!(image.resolution()[0] > 0 && image.resolution()[1] > 0);
        }
    }

    #[test]
    fn bundled_icons_are_white_for_tinting() {
        for bytes in [
            &include_bytes!("../../assets/icons/chevron_left.svg")[..],
            &include_bytes!("../../assets/icons/chevron_right.svg")[..],
            &include_bytes!("../../assets/icons/star_outline.svg")[..],
            &include_bytes!("../../assets/icons/star_filled.svg")[..],
        ] {
            let text = std::str::from_utf8(bytes).expect("SVG is UTF-8");
            assert!(text.contains("fill=\"#FFFFFF\""), "{text}");
        }
    }

    #[test]
    fn toolbar_images_are_built_from_bundled_sources() {
        let _ = (
            chevron_left(),
            chevron_right(),
            star_outline(),
            star_filled(),
        );
    }
}
