//! The app icon (`assets/hex.svg`, from `packaging/icons/`): "01" inside a hexagon on
//! an amber tile. In small sizes it is a bolder drawing. An image, not a gpui `svg`, because gpui
//! paints an `svg` in one color and the icon has several.

use std::sync::{Arc, LazyLock};

use gpui_kit::*;

/// The icons, parsed once and shared, so gpui's image cache keeps one rasterization per size.
static LARGE: LazyLock<Arc<Image>> = LazyLock::new(|| icon(include_bytes!("../../assets/hex.svg")));
static SMALL: LazyLock<Arc<Image>> =
    LazyLock::new(|| icon(include_bytes!("../../assets/hex-small.svg")));

fn icon(bytes: &[u8]) -> Arc<Image> {
    Arc::new(Image::from_bytes(ImageFormat::Svg, bytes.to_vec()))
}

/// The icon, `size` logical pixels square.
pub fn logo(size: f32) -> Img {
    let icon = match size < 40.0 {
        true => SMALL.clone(),
        false => LARGE.clone(),
    };
    img(icon).flex_none().size(px(size))
}
