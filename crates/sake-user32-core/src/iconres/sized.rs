//! 資源のアイコンの組から、指定の大きさのアイコンを作る (comctl32 6 の LoadIconWithScaleDown、guest/iconscale.golden)。
//!
//! 組の中では、求めた幅より小さくない像のうち一番小さいもの、無ければ一番大きいものを使う。1 ビットの像は
//! CreateIconFromResource と同じに伸縮し、32 ビットと PNG の像の縮小は透明度を掛けた値の WIC の Fant と同じ値になる (x64 の Windows)。
//! 他の深さの DIB は像の大きさのまま作る。x86 の Windows の 32 ビットの縮小は丸めが違い、拡大と 4・8 ビットの伸縮はどの
//! 並びの伸縮とも違う値になるので拒む。

use sake_geom::Size;
use sake_num::{Absent, OrAbsent as _};
use sake_image::{Conversion, File, Format, Held, Interpolation, Rect, Scaler};
use sake_raster::gdi::iconfit::masked;

use super::{Desired, Made, Plane, header, made};
use crate::cases::User32Case;
use crate::icon::{mono_bit, packed_plane};

/// アイコンの組の表の見出しの長さ。
const GROUP_HEADER: usize = 6;
/// 表の一つの像の長さ。
const GROUP_ENTRY: usize = 14;
/// PNG の初めの 8 バイト。
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";

/// 組の中の像。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Group {
    /// 像の RT_ICON の番号。
    pub id: u16,
    /// 幅と高さ。
    pub side: u32,
}

/// 求める大きさ (0 は像の大きさ) と、呼んだプログラムが 64 ビットか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wanted {
    /// 幅と高さ。
    pub size: Size<u32>,
    /// 64 ビットのプログラムか。
    pub wide: bool,
}

fn word(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at.checked_add(2)?)?.try_into().ok()?))
}

/// RT_GROUP_ICON の内容 `group` から、大きさ `size` に使う像を選ぶ。
///
/// # 契約
/// - 拒む: 組でない内容、幅と高さの違う像、同じ大きさの像が二つある組、幅と高さの違う大きさ、像が二つ以上の組の 0 の大きさ
/// - 後: 幅が `size` より小さくない像のうち一番小さいもの、無ければ一番大きいもの @test(the_smallest_image_not_smaller_is_taken)
pub fn choose(group: &[u8], size: Size<u32>) -> Result<Group, User32Case> {
    let form = User32Case::CursorImageForm;
    if word(group, 0) != Some(0) || word(group, 2) != Some(1) || size.width != size.height {
        return Err(form);
    }
    let count = usize::from(word(group, 4).ok_or(form)?);
    let mut images = Vec::new();
    for index in 0..count {
        let at = GROUP_HEADER.saturating_add(index.saturating_mul(GROUP_ENTRY));
        let entry = group.get(at..at.saturating_add(GROUP_ENTRY)).ok_or(form)?;
        let side = |byte: Option<&u8>| byte.map(|byte| if *byte == 0 { 256 } else { u32::from(*byte) });
        let width = side(entry.first()).ok_or(form)?;
        if side(entry.get(1)) != Some(width) || images.iter().any(|image: &Group| image.side == width) {
            return Err(form);
        }
        images.push(Group { id: word(entry, 12).ok_or(form)?, side: width });
    }
    if size.width == 0 {
        return match images.as_slice() {
            [one] => Ok(*one),
            _ => Err(form),
        };
    }
    images.sort_by_key(|image| image.side);
    images.iter().find(|image| image.side >= size.width).or_else(|| images.last()).copied().ok_or(form)
}

/// PNG の像を、上の行からの透明度つきの画素と、全て不透明の AND の面にする。
fn png(image: &[u8], side: u32) -> Result<Made, User32Case> {
    let form = User32Case::CursorImageForm;
    let file = File::read(image).map_err(|_| form)?;
    let picture = file.pictures.first().ok_or(form)?;
    if picture.size.width != side || picture.size.height != side {
        return Err(form);
    }
    let rows = picture.pixels.as_ref().map_err(|_| form)?;
    let conversion = Conversion::new(picture.format, picture.palette.as_ref(), Format::Bgra32, None).map_err(|_| form)?;
    let mut pixels = Vec::new();
    for y in 0..side {
        let mut line = vec![0; usize::try_from(side).map_err(|_| form)?.saturating_mul(4)];
        conversion.row(side, rows.row(y), &mut line);
        pixels.extend(line.as_chunks::<4>().0.iter().map(|pixel| u32::from_le_bytes(*pixel)));
    }
    let and = packed_plane(&vec![0; pixels.len()], Size { width: side, height: side });
    Ok(Made { hot: sake_geom::Point { x: 0, y: 0 }, size: Size { width: side, height: side }, and, xor: Plane::Alpha(pixels) })
}

/// 色に透明度を掛けて (四捨五入) 持つ画素。
fn premultiplied(pixel: u32) -> u32 {
    let [blue, green, red, alpha] = pixel.to_le_bytes();
    let by = |color: u8| {
        let [low, _] = ((u16::from(color).saturating_mul(u16::from(alpha)).saturating_add(127)) / 255).to_le_bytes();
        low
    };
    u32::from_le_bytes([by(blue), by(green), by(red), alpha])
}

/// [`premultiplied`] の逆: 色を透明度で割って切り捨て、255 で止める。透明なら 0。
fn straight(pixel: u32) -> u32 {
    let [blue, green, red, alpha] = pixel.to_le_bytes();
    let by = |color: u8| {
        let value = u16::from(color).saturating_mul(255).checked_div(u16::from(alpha)).absent(Absent::DividedByZero, 0).min(255);
        let [low, _] = value.to_le_bytes();
        low
    };
    u32::from_le_bytes([by(blue), by(green), by(red), alpha])
}

/// 透明度つきの画素 `pixels` を、一辺 `from` から `to` に縮める: 透明度を掛けた値を WIC の Fant で縮め、透明度で割り戻す。
fn shrunk(pixels: &[u32], from: u32, to: u32) -> Result<Vec<u32>, User32Case> {
    let form = User32Case::CursorImageForm;
    let (source, target) = (sake_image::Size { width: from, height: from }, sake_image::Size { width: to, height: to });
    let scaler = Scaler::new(Interpolation::Fant, Format::Pbgra32, None, source, target).map_err(|_| form)?;
    let bytes: Vec<u8> = pixels.iter().flat_map(|pixel| premultiplied(*pixel).to_le_bytes()).collect();
    let mut held = Held::default();
    let part = scaler.part(Rect { x: 0, y: 0, size: target }, &held).ok_or(form)?;
    let stride = usize::try_from(from).map_err(|_| form)?.saturating_mul(4);
    let mut rows = Vec::new();
    for read in part.reads() {
        let mut lines = Vec::new();
        for y in read.y..read.y.saturating_add(read.size.height) {
            let start = usize::try_from(y).map_err(|_| form)?.saturating_mul(stride).saturating_add(usize::try_from(read.x).map_err(|_| form)?.saturating_mul(4));
            let width = usize::try_from(read.size.width).map_err(|_| form)?.saturating_mul(4);
            lines.extend_from_slice(bytes.get(start..start.saturating_add(width)).ok_or(form)?);
        }
        rows.push(lines);
    }
    Ok(part.pixels(&mut held, rows).as_chunks::<4>().0.iter().map(|pixel| straight(u32::from_le_bytes(*pixel))).collect())
}

/// 2 バイトの境の 1 ビットの面を、画素ごとの真偽にする。
fn bits(plane: &[u8], side: u32) -> Vec<bool> {
    (0..side).flat_map(|y| (0..side).map(move |x| mono_bit(plane, side, sake_geom::Point { x, y }) == Some(true))).collect()
}

/// 選んだ像 `image` (RT_ICON の内容) から、`wanted` のアイコンの面を作る。熱点は中央。
///
/// # 契約
/// - 拒む: 1 ビットでない DIB の大きさの違う伸縮のうち色の面が透明度つきでないもの、32 ビットと PNG の拡大と 32 ビットのプログラムの縮小、読めない像
/// - 後: 求めた大きさ (0 は像の大きさ) の面 @test(an_exact_size_is_taken_as_it_is) @test(sake::guests iconscale::the_default_host_matches_windows)
pub fn sized(image: &[u8], chosen: Group, wanted: Wanted) -> Result<Made, User32Case> {
    let form = User32Case::CursorImageForm;
    let side = if wanted.size.width == 0 { chosen.side } else { wanted.size.width };
    let desired = Desired(Size { width: side, height: side });
    let mut icon = if image.starts_with(PNG) {
        png(image, chosen.side)?
    } else {
        let head = header(image.get(..40).ok_or(form)?)?.ok_or(form)?;
        if head.bits == 1 {
            made(image, head, desired, false)?
        } else {
            made(image, head, Desired(Size { width: chosen.side, height: chosen.side }), false)?
        }
    };
    if icon.size.width != side {
        let Plane::Alpha(pixels) = &icon.xor else { return Err(form) };
        if side > chosen.side || !wanted.wide {
            return Err(form);
        }
        let shrink = |side: u32| usize::try_from(side).map_err(|_| form);
        let (from, to) = (shrink(chosen.side)?, shrink(side)?);
        let and = masked(&bits(&icon.and, chosen.side), Size { width: from, height: from }, Size { width: to, height: to });
        let and = packed_plane(&and.iter().map(|bit| u32::from(*bit)).collect::<Vec<_>>(), Size { width: side, height: side });
        icon = Made { hot: sake_geom::Point { x: 0, y: 0 }, size: Size { width: side, height: side }, and, xor: Plane::Alpha(shrunk(pixels, chosen.side, side)?) };
    }
    icon.hot = sake_geom::Point { x: (side / 2).cast_signed(), y: (side / 2).cast_signed() };
    Ok(icon)
}

#[cfg(test)]
mod tests;
