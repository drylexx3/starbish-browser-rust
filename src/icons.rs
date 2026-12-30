//! Iconos SVG propios de Starbish (mismos de la 1.8), embebidos en el
//! binario y rasterizados con librsvg vía gdk-pixbuf. Sin assets sueltos.

use gtk4::gdk_pixbuf::PixbufLoader;
use gtk4::prelude::*;
use gtk4::{gdk, Image};

macro_rules! icon {
    ($name:literal) => {
        include_bytes!(concat!("../assets/icons/", $name, ".svg")) as &[u8]
    };
}

pub fn svg_bytes(name: &str) -> Option<&'static [u8]> {
    Some(match name {
        "back" => icon!("back"),
        "forward" => icon!("forward"),
        "reload" => icon!("reload"),
        "stop" => icon!("stop"),
        "home" => icon!("home"),
        "star" => icon!("star"),
        "star-filled" => icon!("star-filled"),
        "shield" => icon!("shield"),
        "download" => icon!("download"),
        "identity" => icon!("identity"),
        "sliders" => icon!("sliders"),
        "plus" => icon!("plus"),
        "x" => icon!("x"),
        "minus" => icon!("minus"),
        "chevron-up" => icon!("chevron-up"),
        "chevron-down" => icon!("chevron-down"),
        "search" => icon!("search"),
        "lock" => icon!("lock"),
        "alert" => icon!("alert"),
        "globe" => icon!("globe"),
        "trash" => icon!("trash"),
        "folder" => icon!("folder"),
        "external" => icon!("external"),
        "check" => icon!("check"),
        "file" => icon!("file"),
        "zoom" => icon!("zoom"),
        "pin" => icon!("pin"),
        "copy" => icon!("copy"),
        "keyboard" => icon!("keyboard"),
        "book" => icon!("book"),
        "code" => icon!("code"),
        "play" => icon!("play"),
        "brand" => icon!("brand"),
        _ => return None,
    })
}

/// Textura rasterizada del icono a `size` px (SVG vectorial, nítido).
pub fn texture(name: &str, size: i32) -> Option<gdk::Texture> {
    let bytes = svg_bytes(name)?;
    let loader = PixbufLoader::with_mime_type("image/svg+xml").ok()?;
    loader.set_size(size, size);
    loader.write(bytes).ok()?;
    loader.close().ok()?;
    let pixbuf = loader.pixbuf()?;
    Some(gdk::Texture::for_pixbuf(&pixbuf))
}

pub fn image(name: &str, size: i32) -> Image {
    let img = Image::new();
    img.set_pixel_size(size);
    img.set_size_request(size, size);
    img.set_halign(gtk4::Align::Center);
    img.set_valign(gtk4::Align::Center);
    img.set_hexpand(false);
    img.set_vexpand(false);
    if let Some(tex) = texture(name, size * 2) {
        img.set_paintable(Some(&tex));
    }
    img
}

/// Marca orca grande pa' la página de inicio.
pub fn brand_image(size: i32) -> Image {
    image("brand", size)
}
