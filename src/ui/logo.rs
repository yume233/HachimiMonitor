use gpui::{Image, ImageFormat};
use std::sync::{Arc, OnceLock};

const LOGO_PNG_BYTES: &[u8] = include_bytes!("../../assets/logo.png");

static LOGO_IMAGE: OnceLock<Arc<Image>> = OnceLock::new();

pub fn app_logo_image() -> Arc<Image> {
    LOGO_IMAGE
        .get_or_init(|| Arc::new(Image::from_bytes(ImageFormat::Png, LOGO_PNG_BYTES.to_vec())))
        .clone()
}
