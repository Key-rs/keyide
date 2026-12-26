//! 标题栏渐变提供者（F-3）：产品包注入渐变图像生成算法；通用 UI 只消费 `Image`，
//! 未安装提供者时降级为当前背景色的纯色 PNG。

use std::rc::Rc;

use gpui_kit::{App, Global, Hsla, Image, ImageFormat, Pixels, Rgba};

use super::tokens::TitleBar;

/// 标题栏渐变参数（中性 DTO；由主题令牌与调用点栏高组成）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TitleBarGradientParams {
    pub background: Hsla,
    pub center: Hsla,
    pub right_width: Pixels,
    pub fade_height: Pixels,
    pub bar_height: Pixels,
    pub left_width: Pixels,
}

impl TitleBarGradientParams {
    pub fn new(
        background: Hsla,
        center: Hsla,
        right_width: Pixels,
        fade_height: Pixels,
        bar_height: Pixels,
        left_width: Pixels,
    ) -> Self {
        Self {
            background,
            center,
            right_width,
            fade_height,
            bar_height,
            left_width,
        }
    }
}

/// 由主题标题栏令牌与栏高构造打开工程态渐变参数。
pub fn open_gradient_params(bar: &TitleBar, bar_height: Pixels) -> TitleBarGradientParams {
    TitleBarGradientParams::new(
        bar.background,
        bar.open_gradient,
        bar.gradient_width,
        bar.gradient_height,
        bar_height,
        bar.open_gradient_left,
    )
}

pub(crate) fn home_gradient_params(bar: &TitleBar, bar_height: Pixels) -> TitleBarGradientParams {
    TitleBarGradientParams::new(
        bar.background,
        bar.home_gradient,
        bar.gradient_width,
        bar.gradient_height,
        bar_height,
        bar.home_gradient_left,
    )
}

/// 标题栏渐变图像提供者（产品包实现；例如品牌渐变算法）。
pub trait TitleBarGradientProvider: 'static {
    fn gradient_image(&self, params: TitleBarGradientParams) -> Image;
}

struct TitleBarGradientProviderState(Option<Rc<dyn TitleBarGradientProvider>>);

impl Global for TitleBarGradientProviderState {}

/// 安装标题栏渐变提供者（覆盖已有提供者）。
pub fn install_title_bar_gradient_provider(
    cx: &mut App,
    provider: Rc<dyn TitleBarGradientProvider>,
) {
    cx.set_global(TitleBarGradientProviderState(Some(provider)));
}

/// 中性纯色降级提供者（无产品渐变算法时使用）。
pub struct SolidTitleBarGradientProvider;

impl TitleBarGradientProvider for SolidTitleBarGradientProvider {
    fn gradient_image(&self, params: TitleBarGradientParams) -> Image {
        Image::from_bytes(ImageFormat::Png, solid_png(params.background))
    }
}

/// 当前标题栏渐变图像；未安装提供者时回退纯色背景 PNG。
pub fn current_title_bar_gradient(cx: &App, params: TitleBarGradientParams) -> Image {
    cx.try_global::<TitleBarGradientProviderState>()
        .and_then(|state| state.0.clone())
        .map_or_else(
            || SolidTitleBarGradientProvider.gradient_image(params),
            |provider| provider.gradient_image(params),
        )
}

/// 1×1 纯色 RGB PNG（stored zlib block，不依赖压缩库/产品资产）。
fn solid_png(color: Hsla) -> Vec<u8> {
    let rgba = Rgba::from(color);
    let byte = |value: f32| (value.clamp(0., 1.) * 255.).round() as u8;
    let raw = [0, byte(rgba.r), byte(rgba.g), byte(rgba.b)];
    let mut out = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&1u32.to_be_bytes());
    ihdr.extend_from_slice(&1u32.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    write_chunk(&mut out, b"IHDR", &ihdr);
    let mut idat = vec![0x78, 0x01, 1];
    idat.extend_from_slice(&(raw.len() as u16).to_le_bytes());
    idat.extend_from_slice(&(!(raw.len() as u16)).to_le_bytes());
    idat.extend_from_slice(&raw);
    idat.extend_from_slice(&adler32(&raw).to_be_bytes());
    write_chunk(&mut out, b"IDAT", &idat);
    write_chunk(&mut out, b"IEND", &[]);
    out
}

fn write_chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let crc = crc32_update(crc32_update(0xffff_ffff, kind), data) ^ 0xffff_ffff;
    out.extend_from_slice(&crc.to_be_bytes());
}

fn crc32_update(mut crc: u32, bytes: &[u8]) -> u32 {
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xedb8_8320 & mask);
        }
    }
    crc
}

fn adler32(bytes: &[u8]) -> u32 {
    let mut a = 1u32;
    let mut b = 0u32;
    for &byte in bytes {
        a = (a + u32::from(byte)) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::TestAppContext;
    use gpui_kit::component::try_parse_color;
    use gpui_kit::px;

    fn params() -> TitleBarGradientParams {
        let color = try_parse_color("#26282C").expect("颜色");
        TitleBarGradientParams::new(color, color, px(8.), px(16.), px(4.), px(4.))
    }

    #[test]
    fn solid_fallback_is_a_valid_single_pixel_png() {
        let color = try_parse_color("#26282C").expect("颜色");
        let png = solid_png(color);
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(&png[12..16], b"IHDR");
        assert_eq!(png[16..20], 1u32.to_be_bytes());
        assert_eq!(png[20..24], 1u32.to_be_bytes());
        assert_eq!(&png[png.len() - 8..], b"IEND\xae\x42\x60\x82");
        let other = solid_png(try_parse_color("#664832").expect("颜色"));
        assert_ne!(png, other);
    }

    #[gpui_kit::test]
    fn installed_gradient_provider_overrides_solid_fallback(cx: &mut TestAppContext) {
        use std::cell::Cell;
        use std::rc::Rc as StdRc;

        let fallback = cx.update(|cx| current_title_bar_gradient(cx, params()));
        let _ = fallback;

        struct ProbeProvider(StdRc<Cell<usize>>);
        impl TitleBarGradientProvider for ProbeProvider {
            fn gradient_image(&self, params: TitleBarGradientParams) -> Image {
                self.0.set(self.0.get() + 1);
                SolidTitleBarGradientProvider.gradient_image(params)
            }
        }

        let calls = StdRc::new(Cell::new(0));
        let provider: Rc<dyn TitleBarGradientProvider> = Rc::new(ProbeProvider(calls.clone()));
        cx.update(|cx| install_title_bar_gradient_provider(cx, provider));
        cx.update(|cx| {
            let _ = current_title_bar_gradient(cx, params());
            let _ = current_title_bar_gradient(cx, params());
        });
        assert_eq!(calls.get(), 2, "安装提供者后应由产品提供者生成渐变");
    }
}
