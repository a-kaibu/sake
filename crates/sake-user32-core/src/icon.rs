//! カーソルとアイコンの面の並び: 資源の組、DIB の色表と面、GetIconInfo と CreateIconIndirect の白黒の面。
//!
//! 規則は Windows 実機の出力 (guest/rescursor.golden・cursor8.golden・iconinfo.golden・iconmade.golden) で測った。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_gdi32_core::surface::{Depth, Layout, Quad, from_raw, to_raw};
use sake_geom::{Point, Size};
use sake_num::{Absent, OrAbsent};
use sake_raster::color::Rgb;

use crate::le::{dword, word};

/// 測った像の幅と高さ。
pub const MEASURED_SIDE: u32 = 32;
/// 測った組の見出しの大きさ (reserved・type・count) と、一つの項目の大きさ。
const GROUP_HEADER: usize = 6;
const GROUP_ENTRY: usize = 14;
/// BITMAPINFOHEADER の大きさ。
const INFO_LEN: usize = 40;
/// 読む像の最も大きいバイト数 (256 色の像: 熱点 4、BITMAPINFOHEADER、256 色の表、1024 画素、AND の面)。
pub const IMAGE_LIMIT: u32 = 4 + 40 + 256 * 4 + MEASURED_SIDE * MEASURED_SIDE + MEASURED_SIDE * MEASURED_SIDE / 8;

/// 読めないカーソルの組。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroupRefusal {
    /// カーソルの組の見出しでない。
    Broken,
    /// 像が一つでない。
    ManyImages,
}

/// RT_GROUP_CURSOR の内容から、一つだけの像の RT_CURSOR の番号。
///
/// # 契約
/// - 拒む: カーソルの組でない見出しは `Broken`、一つでない像の数は `ManyImages` @test(a_group_names_its_only_image)
/// - 後: 項目に書いた大きさに関わらず、像の番号 @test(a_group_names_its_only_image) @test(sake::guests rescursor::the_default_host_matches_windows)
pub fn group_image(group: &[u8]) -> Result<u16, GroupRefusal> {
    if group.len() < GROUP_HEADER.saturating_add(GROUP_ENTRY) || word(group, 0) != 0 || word(group, 2) != 2 {
        return Err(GroupRefusal::Broken);
    }
    if word(group, 4) != 1 {
        return Err(GroupRefusal::ManyImages);
    }
    // 一つだけの項目は、書いた大きさ・面・色に関わらずその像を使う (guest/rescursor.golden の krkr.form・wide.form)。
    Ok(word(group, GROUP_HEADER.saturating_add(12)))
}

/// RT_GROUP_ICON の内容から、32x32 で色の一番多い像の RT_ICON の番号。
///
/// # 契約
/// - 拒む: アイコンの組でない見出しと、32x32 の 256 色までの像の無い組は `Broken` @test(an_icon_group_takes_the_most_colors)
/// - 後: 色のビット数が一番大きい 32x32 の像の番号 (Windows 実機 guest/staticicon.golden の BOTH) @test(an_icon_group_takes_the_most_colors)
pub fn icon_image(group: &[u8]) -> Result<u16, GroupRefusal> {
    if group.len() < GROUP_HEADER || word(group, 0) != 0 || word(group, 2) != 1 {
        return Err(GroupRefusal::Broken);
    }
    let entries = group.get(GROUP_HEADER..).absent(Absent::PastEnd, &[]).as_chunks::<GROUP_ENTRY>().0.iter().map(<[u8; GROUP_ENTRY]>::as_slice).take(usize::from(word(group, 4)));
    let side = [MEASURED_SIDE.to_le_bytes()[0]; 2];
    entries
        .filter(|entry| entry.starts_with(&side) && word(entry, 6) <= 8)
        .max_by_key(|entry| word(entry, 6))
        .map(|entry| word(entry, 12))
        .ok_or(GroupRefusal::Broken)
}

/// 32x32 のアイコンの画素 `at` を、下の色 `old` の上に描いた色: AND の面が 1 なら下の色と XOR の色の排他的論理和、0 なら XOR の色。
///
/// # 契約
/// - 拒む: 面の外の画素は `None` @test(icon_pixels_keep_the_background_under_the_mask)
/// - 後: 上の色 (白黒の XOR の面は 1 が白) @test(icon_pixels_keep_the_background_under_the_mask) @test(sake::guests staticicon::the_default_host_matches_windows)
#[must_use]
pub fn shaded(faces: &Faces, at: Point<u32>, old: Rgb) -> Option<Rgb> {
    let under = mono_bit(&faces.and, MEASURED_SIDE, at)?;
    let color = match &faces.xor {
        Face::Mono(plane) => {
            let level = if mono_bit(plane, MEASURED_SIDE, at)? { 0xFF } else { 0 };
            Rgb { red: level, green: level, blue: level }
        }
        Face::Color(colors) => {
            let index = at.y.saturating_mul(MEASURED_SIDE).saturating_add(at.x);
            let [blue, green, red, _] = colors.get(len_of(index))?.to_le_bytes();
            Rgb { red, green, blue }
        }
    };
    Some(if under { Rgb { red: old.red ^ color.red, green: old.green ^ color.green, blue: old.blue ^ color.blue } } else { color })
}

/// アイコンの Static の、縁の幅 `edge` のウィンドウの大きさ (SS_CENTERIMAGE でなく、アイコンが在るとき)。
///
/// # 契約
/// - 後: 32x32 と両側の縁 (Windows 実機 guest/staticicon.golden の SS_SUNKEN は 34x34) @test(icon_statics_wrap_the_icon_in_the_edge)
#[must_use]
pub const fn static_extent(edge: i32) -> Size<i32> {
    let side = MEASURED_SIDE.cast_signed().saturating_add(edge.saturating_mul(2));
    Size { width: side, height: side }
}

/// 大きさ `client` のクライアントでのアイコンの左上。
///
/// # 契約
/// - 拒む: `centered` (SS_CENTERIMAGE) でクライアントが 32x32 より小さければ `None`
/// - 後: `centered` なら余りの半分 (切り捨て)、他は左上 @test(centered_icons_take_half_of_the_spare_room)
#[must_use]
pub fn static_origin(client: Size<u32>, centered: bool) -> Option<Point<i32>> {
    if !centered {
        return Some(Point { x: 0, y: 0 });
    }
    let half = |room: u32| i32::try_from(room.checked_sub(MEASURED_SIDE)? / 2).ok();
    Some(Point { x: half(client.width)?, y: half(client.height)? })
}

/// XOR の面。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Face {
    /// 白黒の面 (上から下への行、2 バイトの境)。
    Mono(Vec<u8>),
    /// 画素ごとの 0x00RRGGBB (上の行から)。
    Color(Vec<u32>),
}

/// カーソルの DIB の二つの面。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Faces {
    /// AND の面。
    pub and: Vec<u8>,
    /// XOR の面。
    pub xor: Face,
}

/// 読めないカーソルの DIB。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DibRefusal {
    /// 32x32 の白黒か受ける深さの圧縮の無い DIB でない。
    Shape,
    /// 色表か面に足りない。
    Short,
}

/// カーソルの DIB (BITMAPINFOHEADER・色表・XOR の面・AND の面、下の行から) の面。`colored` は白黒の他に受ける深さ。
///
/// # 契約
/// - 拒む: 32x32 の白黒か `colored` の圧縮の無い DIB (色の数の欄は 0 か、ビット数の全ての色の数) でなければ `Shape`、色表か面に足りなければ `Short` @test(a_cut_cursor_dib_is_refused)
/// - 後: 上から下への行の AND と XOR の面 (`colored` は色表の色) @test(cursor_faces_come_out_top_down) @test(sake::guests cursor8::the_default_host_matches_windows)
pub fn dib_faces(dib: &[u8], colored: Depth) -> Result<Faces, DibRefusal> {
    let depth = match word(dib, 14) {
        1 => Depth::Indexed1,
        bits if bits == colored.bits() => colored,
        _ => return Err(DibRefusal::Shape),
    };
    let colors = 1u32.checked_shl(u32::from(depth.bits())).absent(Absent::OutOfRange, 0);
    let fits = dword(dib, 0) == 40
        && dword(dib, 4) == MEASURED_SIDE
        && dword(dib, 8) == MEASURED_SIDE.saturating_mul(2)
        && word(dib, 12) == 1
        && dword(dib, 16) == 0
        && [0, colors].contains(&dword(dib, 32));
    let side = MEASURED_SIDE.cast_signed();
    let (Some(xor), Some(mask), true) = (Layout::new(Size { width: side, height: side }, depth), Layout::new(Size { width: side, height: side }, Depth::Indexed1), fits) else {
        return Err(DibRefusal::Shape);
    };
    let parts = image_parts(xor, mask);
    let (Some(table), Some(xor_plane), Some(and_plane)) = (dib.get(parts.table), dib.get(parts.xor), dib.get(parts.and)) else {
        return Err(DibRefusal::Short);
    };
    let xor = if depth == Depth::Indexed1 {
        Face::Mono(from_top(xor_plane, xor))
    } else {
        Face::Color(colors_from_top(xor_plane, xor, table).ok_or(DibRefusal::Short)?)
    };
    Ok(Faces { and: from_top(and_plane, mask), xor })
}

/// カーソルの DIB の中の、色表と二つの面の範囲。
#[derive(Clone, Debug, PartialEq, Eq)]
struct ImageParts {
    table: core::ops::Range<usize>,
    xor: core::ops::Range<usize>,
    and: core::ops::Range<usize>,
}

/// 32 ビットのバイト数の、切れ端の長さ。
fn len_of(bytes: u32) -> usize {
    match usize::try_from(bytes) {
        Ok(len) => len,
        Err(core::num::TryFromIntError { .. }) => usize::MAX,
    }
}

/// XOR の面の並び `xor` と AND の面の並び `mask` のカーソルの DIB の、色表と面の範囲。
///
/// # 契約
/// - 後: 見出しの後に、色表 (ビット数の色を 4 バイトずつ)、XOR の面、AND の面が隙間なく続く @kani(cursor_image_parts) @test(cursor_faces_come_out_top_down)
fn image_parts(xor: Layout, mask: Layout) -> ImageParts {
    let colors = 1usize.checked_shl(u32::from(xor.depth().bits().min(8))).absent(Absent::OutOfRange, 0);
    let table = INFO_LEN.saturating_add(4usize.saturating_mul(colors));
    let planes = table.saturating_add(len_of(xor.bytes()));
    let end = planes.saturating_add(len_of(mask.bytes()));
    ImageParts { table: INFO_LEN..table, xor: table..planes, and: planes..end }
}

/// 下の行から並ぶ面 `plane` を、上の行から並べ直す。
///
/// # 契約
/// - 後: 行の順だけを逆にした面 @test(cursor_faces_come_out_top_down)
fn from_top(plane: &[u8], layout: Layout) -> Vec<u8> {
    let mut out = Vec::with_capacity(plane.len());
    for row in plane.chunks_exact(len_of(layout.stride()).max(1)).rev() {
        out.extend_from_slice(row);
    }
    out
}

/// 色表 `table` (BGR と予約の 4 バイトずつ) のある面 `plane` の色を、上の行から並べる。
///
/// # 契約
/// - 拒む: 面か色表が足りなければ `None`
/// - 後: 画素ごとの 0x00RRGGBB @test(cursor_faces_come_out_top_down)
fn colors_from_top(plane: &[u8], layout: Layout, table: &[u8]) -> Option<Vec<u32>> {
    let palette: Vec<Quad> = table.as_chunks::<4>().0.iter().map(|quad| Quad::from_bytes(*quad)).collect();
    let band = layout.band(0..layout.height())?;
    let mut out = Vec::new();
    for y in 0..layout.height() {
        for x in 0..layout.width() {
            let color = from_raw(band.get(plane, Point { x, y })?, layout.depth(), &palette)?;
            out.push(to_raw(color, Depth::Rgb32, &[])?);
        }
    }
    Some(out)
}

/// 幅 `width` の白黒の面の、一行のバイト数。
///
/// # 契約
/// - 後: 幅のビットが入る、2 の倍数のバイト数 @kani(user_icon_plane_bit)
#[must_use]
pub const fn plane_row(width: u32) -> u32 {
    (width.saturating_add(15) / 16).saturating_mul(2)
}

/// 大きさ `size` の白黒の面の、バイト数。
///
/// # 契約
/// - 後: [`plane_row`] の高さ倍 @test(packed_planes_expand_back)
#[must_use]
pub fn plane_len(size: Size<u32>) -> usize {
    len_of(plane_row(size.width).saturating_mul(size.height))
}

/// 幅 `width` の白黒の面で、画素 `at` のあるバイトの位置とずらす数。
///
/// # 契約
/// - 後: 行の中では上のビットから左の画素。面の中の別の画素は別のビット @kani(user_icon_plane_bit)
const fn plane_bit(width: u32, at: Point<u32>) -> (u32, u32) {
    (at.y.saturating_mul(plane_row(width)).saturating_add(at.x / 8), 7u32.saturating_sub(at.x % 8))
}

/// 幅 `width` の白黒の面 `plane` の画素 `at` のビット。
///
/// # 契約
/// - 拒む: 幅の右か、面の外の位置なら `None`
/// - 後: 行の中では上のビットから左の画素 @test(mono_bits_read_the_packed_planes)
#[must_use]
pub fn mono_bit(plane: &[u8], width: u32, at: Point<u32>) -> Option<bool> {
    let (byte, shift) = plane_bit(width, at);
    let byte = plane.get(usize::try_from(byte).ok().filter(|_| at.x < width)?)?;
    Some(byte >> shift & 1 != 0)
}

/// 大きさ `size` の画素 `pixels` (0 でなければ 1) の白黒の面。[`expanded`] の逆。
///
/// # 契約
/// - 後: 上の行から、行を 2 バイトへ揃え、上のビットから左の画素を並べた面 (足りない画素は 0) @kani(user_icon_plane_packs) @test(packed_planes_expand_back)
#[must_use]
pub fn packed_plane(pixels: &[u32], size: Size<u32>) -> Vec<u8> {
    let mut plane = vec![0u8; plane_len(size)];
    let mut pixels = pixels.iter();
    for y in 0..size.height {
        for x in 0..size.width {
            let (at, shift) = plane_bit(size.width, Point { x, y });
            if let (Some(1..), Some(byte), Some(bit)) = (pixels.next(), plane.get_mut(len_of(at)), 1u8.checked_shl(shift)) {
                *byte |= bit;
            }
        }
    }
    plane
}

/// 大きさ `size` の白黒の面 `plane` の画素 (1 は白、0 は黒)。
///
/// # 契約
/// - 後: 上の行から並べた幅 × 高さの色 (面に無いバイトは 0) @test(planes_expand_from_the_top_bit) @test(packed_planes_expand_back)
#[must_use]
pub fn expanded(plane: &[u8], size: Size<u32>) -> Vec<Rgb> {
    let mut colors = Vec::new();
    for y in 0..size.height {
        for x in 0..size.width {
            let (at, shift) = plane_bit(size.width, Point { x, y });
            let byte = plane.get(len_of(at)).copied().absent(Absent::PastEnd, 0);
            let level = if byte.checked_shr(shift).absent(Absent::OutOfRange, 0) & 1 == 1 { 0xFF } else { 0 };
            colors.push(Rgb { red: level, green: level, blue: level });
        }
    }
    colors
}

/// 画素 `texels` (上の 8 ビットの下に赤・緑・青) の色。
///
/// # 契約
/// - 後: 画素の順の色 @test(texels_keep_their_low_three_bytes)
#[must_use]
pub fn tinted(texels: &[u32]) -> Vec<Rgb> {
    texels.iter().map(|texel| {
        let [blue, green, red, _] = texel.to_le_bytes();
        Rgb { red, green, blue }
    }).collect()
}
