//! 标题栏左端的 Islands 渐变纹理（PLAN §2.5 第 16 档）。
//!
//! 移植 `IslandsGradientPainter.doGradientPaint` 与 `ColorUtil.blendColorsInRgb`：
//! 水平左半主色→混合色（按 `sqrt(main²(1-v)+center²v)`，v=0.85）、右半混合色→主色
//! （右半长取主题 `RecentProject.MainToolbarGradient.width`），纵向按 `(y+0.5)/height`
//! 淡回主色，最后做 Floyd–Steinberg 抖动。GPUI 的两段 `linear_gradient` 表达不了
//! 双段+垂直淡出+抖动，所以这里生成位图，经标准库自带的 zlib 存储块编成 PNG 交给
//! `img(Image::from_bytes(ImageFormat::Png, …))`——不引 `image` 依赖。

use keyide_ui::api::kit::{Hsla, Image, ImageFormat, Pixels, Rgba};

/// 混合色占的平方权重（`ColorUtil.blendColorsInRgb` 的 v=0.85，平台源码常量）。
const BLEND_V: f64 = 0.85;

/// 生成一张 RGB 渐变的 PNG 字节，尺寸为 `left_width + right_width` × 栏高。
///
/// `fade_height` 是纵向淡出的分母（平台按 300 高生成，顶栏只取前 `bar_height` 行）；
/// `right_width` 是 `RecentProject.MainToolbarGradient.width`（从中心往右淡回主色的长度）。
pub fn png(
    main: Hsla,
    center: Hsla,
    right_width: Pixels,
    fade_height: Pixels,
    bar_height: Pixels,
    left_width: Pixels,
) -> Vec<u8> {
    let w = usize::from(left_width + right_width);
    let h = usize::from(bar_height);
    let pixels = render_rgb(
        to_u8(main),
        to_u8(center),
        left_width,
        right_width,
        fade_height,
        h,
    );
    encode_png_rgb(w, h, &pixels)
}

/// 标题栏背景纹理的 `Image` 源。同一组字节得到同一个 `Image::id`，GPUI 的资产缓存因此复用，
/// 不需要在渲染路径里另存缓存。
pub fn image(
    main: Hsla,
    center: Hsla,
    right_width: Pixels,
    fade_height: Pixels,
    bar_height: Pixels,
    left_width: Pixels,
) -> Image {
    Image::from_bytes(
        ImageFormat::Png,
        png(
            main,
            center,
            right_width,
            fade_height,
            bar_height,
            left_width,
        ),
    )
}

fn to_u8(color: Hsla) -> [u8; 3] {
    let rgba = Rgba::from(color);
    let byte = |v: f32| (v.clamp(0., 1.) * 255.).round() as u8;
    [byte(rgba.r), byte(rgba.g), byte(rgba.b)]
}

fn blend(main: [u8; 3], center: [u8; 3]) -> [u8; 3] {
    let mut out = [0u8; 3];
    for c in 0..3 {
        let m = f64::from(main[c]);
        let f = f64::from(center[c]);
        out[c] = (m * m * (1. - BLEND_V) + f * f * BLEND_V).sqrt().round() as u8;
    }
    out
}

fn render_rgb(
    main: [u8; 3],
    center: [u8; 3],
    left_width: Pixels,
    right_width: Pixels,
    fade_height: Pixels,
    rows: usize,
) -> Vec<[u8; 3]> {
    let left = f64::from(left_width).max(1.);
    let right = f64::from(right_width);
    let total = left + right;
    let w = total.round() as usize;
    let blended = blend(main, center);

    let mut horizontal = vec![[0f64; 3]; w];
    for (x, slot) in horizontal.iter_mut().enumerate() {
        let pc = x as f64 + 0.5;
        let (from, to, frac) = if pc < left {
            (
                [f64::from(main[0]), f64::from(main[1]), f64::from(main[2])],
                to_f64(blended),
                pc / left,
            )
        } else {
            (
                to_f64(blended),
                to_f64(main),
                ((pc - left) / (total - left)).min(1.),
            )
        };
        for c in 0..3 {
            slot[c] = from[c] + (to[c] - from[c]) * frac;
        }
    }

    let fade = f64::from(fade_height).max(1.);
    let mut cur = vec![[0f64; 3]; w];
    let mut nxt = vec![[0f64; 3]; w];
    let mut out = Vec::with_capacity(rows * w);
    for y in 0..rows {
        let alpha = (y as f64 + 0.5) / fade;
        for x in 0..w {
            let mut px = [0u8; 3];
            for c in 0..3 {
                let ideal =
                    horizontal[x][c] + (f64::from(main[c]) - horizontal[x][c]) * alpha + cur[x][c];
                let q = ideal.round().clamp(0., 255.);
                px[c] = q as u8;
                let err = ideal - q;
                if x + 1 < w {
                    cur[x + 1][c] += err * 7. / 16.;
                    nxt[x + 1][c] += err * 1. / 16.;
                }
                if x > 0 {
                    nxt[x - 1][c] += err * 3. / 16.;
                }
                nxt[x][c] += err * 5. / 16.;
            }
            out.push(px);
        }
        std::mem::swap(&mut cur, &mut nxt);
        nxt.fill([0.; 3]);
    }
    out
}

fn to_f64(rgb: [u8; 3]) -> [f64; 3] {
    [f64::from(rgb[0]), f64::from(rgb[1]), f64::from(rgb[2])]
}

/// 最小 PNG 编码器：8 位 RGB（color type 2），zlib 流用 stored block，无需压缩库。
fn encode_png_rgb(width: usize, height: usize, pixels: &[[u8; 3]]) -> Vec<u8> {
    let mut raw = Vec::with_capacity((width * 3 + 1) * height);
    for row in pixels.chunks_exact(width) {
        raw.push(0); // filter: None
        for px in row {
            raw.extend_from_slice(px);
        }
    }

    let mut out = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&(width as u32).to_be_bytes());
    ihdr.extend_from_slice(&(height as u32).to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    write_chunk(&mut out, b"IHDR", &ihdr);

    let mut idat = vec![0x78, 0x01];
    let mut chunks = raw.chunks(65535);
    let mut first = true;
    while let Some(chunk) = chunks.next() {
        let last = chunks.clone().next().is_none();
        if first {
            // 空输入时也要至少写一个块；这里 width/height 都非零。
            first = false;
        }
        idat.push(if last { 1 } else { 0 });
        let len = chunk.len() as u16;
        idat.extend_from_slice(&len.to_le_bytes());
        idat.extend_from_slice(&(!len).to_le_bytes());
        idat.extend_from_slice(chunk);
    }
    if first {
        idat.extend_from_slice(&[1, 0, 0, 0xff, 0xff]);
    }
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
    use keyide_ui::api::kit::px;

    // 真值图 grad-rows.txt：user-9c8b5e67.png（打开工程）row0/row10 的抽样。
    fn assert_near(pixels: &[[u8; 3]], w: usize, x: usize, y: usize, want: u32) {
        let p = pixels[y * w + x];
        let got = [p[0], p[1], p[2]];
        let wanted = [
            ((want >> 16) & 0xff) as u8,
            ((want >> 8) & 0xff) as u8,
            (want & 0xff) as u8,
        ];
        // 抖动误差扩散对舍入模式（half-up vs half-even）敏感：单通道允许 ±1。
        for c in 0..3 {
            assert!(
                got[c].abs_diff(wanted[c]) <= 1,
                "像素 ({x},{y}) 通道 {c}: got #{:02X}{:02X}{:02X}, want #{want:06X}",
                got[0],
                got[1],
                got[2]
            );
        }
    }

    #[test]
    fn the_open_project_gradient_lands_on_the_measured_pixels() {
        let main = [0x26, 0x28, 0x2c];
        let center = [0x66, 0x48, 0x32];
        let pixels = render_rgb(main, center, px(97.), px(600.), px(300.), 40);
        let w = 697;
        // 抽样自 grad-rows.txt 的 y=0 行（与模型逐像素拟合误差最优 lw=97）。
        for (x, want) in [
            (0, 0x26_28_2c),
            (20, 0x32_2e_2d),
            (40, 0x3e_34_2e),
            (70, 0x4f_3c_2f),
            (90, 0x5b_42_31),
            (100, 0x5f_44_31),
            (200, 0x55_3f_30),
            (300, 0x4c_3a_30),
            (400, 0x42_36_2e),
            (500, 0x39_31_2d),
            (600, 0x2f_2c_2d),
            (650, 0x2b_2a_2d),
            (696, 0x26_28_2c),
        ] {
            assert_near(&pixels, w, x, 0, want);
        }
        // 纵向淡出：y=10 x=100 实测 #5D4331。
        assert_near(&pixels, w, 100, 10, 0x5d_43_31);
    }

    #[test]
    fn the_home_gradient_lands_on_the_measured_pixels() {
        // 真值：2026-12-20 用户本机 IDEA Community 2026.3 Home 实机截图
        // （.scratch/idea-ref/user-idea-home-20261220.png，1379×992，100% 缩放，Islands Dark）。
        // row0 逐点取色；center #48314A 为反解并逐像素核对后的中心色。
        let main = [0x26, 0x28, 0x2c];
        let center = [0x48, 0x31, 0x4a];
        let pixels = render_rgb(main, center, px(96.), px(600.), px(300.), 40);
        let w = 696;
        for (x, want) in [
            (0, 0x26282C),
            (20, 0x2C2A32),
            (40, 0x332C37),
            (60, 0x392D3C),
            (80, 0x3F2F42),
            (100, 0x443046),
            (120, 0x433045),
            (140, 0x423044),
            (200, 0x3F2F42),
            (300, 0x3A2D3D),
            (400, 0x352C39),
            (500, 0x302B34),
            (600, 0x2B2A30),
            (650, 0x28292E),
            (695, 0x26282C),
        ] {
            assert_near(&pixels, w, x, 0, want);
        }
        // 纵向淡出：y=10 x=100 实测 #433045。
        assert_near(&pixels, w, 100, 10, 0x433045);
    }

    #[test]
    fn the_png_has_a_valid_signature_header_and_trailer() {
        let main = keyide_ui::api::kit::component::try_parse_color("#26282C").unwrap();
        let center = keyide_ui::api::kit::component::try_parse_color("#664832").unwrap();
        let png = png(main, center, px(600.), px(300.), px(40.), px(97.));
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(&png[12..16], b"IHDR");
        assert_eq!(png[16..20], 697u32.to_be_bytes());
        assert_eq!(png[20..24], 40u32.to_be_bytes());
        assert_eq!(&png[png.len() - 12..png.len() - 8], &[0, 0, 0, 0]);
        assert_eq!(&png[png.len() - 8..], b"IEND\xae\x42\x60\x82");
    }

    #[test]
    fn the_workspace_gradient_keeps_the_full_fade_height() {
        let main = [0x26, 0x28, 0x2c];
        let center = [0x66, 0x48, 0x32];
        let pixels = render_rgb(main, center, px(97.), px(600.), px(300.), 300);
        let w = 697;
        assert_near(&pixels, w, 100, 299, 0x26_28_2c);
        assert_eq!(pixels.len(), w * 300);
    }
}
