//! 詰めた DIB (見出し・色表かマスク・画素の順に並んだもの。ビットマップの資源の中身) を、32 ビットの装置の
//! ビットマップの画素にする。
//!
//! Windows 実機 (英語版 Windows の guest/loadbitmap.golden、資源は guest/loadbitmap.rc) で測った規則:
//! - 見出しは BITMAPINFOHEADER (40 バイト) か BITMAPCOREHEADER (12 バイト)。色表の項目は 4 バイト (RGBQUAD) か 3 バイト
//!   (RGBTRIPLE)。色表の項目の数は biClrUsed (0 なら 2^ビット数)、CORE は 2^ビット数。画素は色表の後から読む (色表が
//!   資源の中に収まっていなくても、資源の後のメモリを色表と画素として読む — core8・rle8)。
//! - 16 ビットの BI_RGB は 5-5-5、BI_BITFIELDS は見出しの後の 3 DWORD のマスク。5・6 ビットのチャンネルは上のビットを
//!   下へ繰り返して 8 ビットにし、10 ビットのチャンネルは上の 8 ビットを取る。
//! - 32 ビットの BI_RGB は上の 8 ビット (色に使わないバイト) も装置のビットマップに残る (GetBitmapBits で読める)。
//!   他の形式の上の 8 ビットは 0。
//! - BI_RLE8・BI_RLE4 は、符号の通りに書かれなかった画素 (行の終わり・飛ばす・早い終わりで残った画素) が黒のまま。
//!   符号は biSizeImage バイトを読む。画像の外の画素は書かない。
//! - 高さが負 (上から下) の DIB は LoadBitmapA が読まない (NULL、最後のエラーは変えない)。

#[cfg(kani)]
mod proofs;

use crate::win::gdi32::cases::Gdi32Case;
use crate::win::gdi32::surface::Rgb;
use crate::win::pixels::{Masks, Widen, read_le};

/// BITMAPINFOHEADER の大きさ。
const INFO: u32 = 40;
/// BITMAPCOREHEADER の大きさ。
const CORE: u32 = 12;
/// 画素の数の上限 (4096 × 4096)。
const MAX_PIXELS: u64 = 1 << 24;

/// 画素の符号の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum Coding {
    /// 色表の番号 (1・4・8 ビット)。
    Indexed(u32),
    /// 8 ビットの連長符号 (BI_RLE8)。
    Rle8,
    /// 4 ビットの連長符号 (BI_RLE4)。
    Rle4,
    /// 16 ビットのマスクの色。
    Fields16(Masks),
    /// 24 ビットの青・緑・赤。
    Rgb24,
    /// 32 ビットの青・緑・赤と残すバイト (BI_RGB)。
    Rgb32,
    /// 32 ビットのマスクの色 (BI_BITFIELDS)。
    Fields32(Masks),
}

/// 見出しから決まる、色表と画素の在りかと形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) struct Layout {
    /// 幅 (画素)。
    pub(in crate::win) width: u32,
    /// 高さ (画素、下の行から並ぶ)。
    pub(in crate::win) height: u32,
    /// 画素の符号の形。
    pub(in crate::win) coding: Coding,
    /// 色表の位置 (中身の先頭から)。
    palette_at: u32,
    /// 色表の項目の数。
    palette_len: u32,
    /// 色表の一つの項目のバイト数 (4 か 3)。
    entry: u32,
    /// 画素の位置 (中身の先頭から)。
    pub(in crate::win) bits_at: u32,
    /// 画素のバイト数。
    pub(in crate::win) bits_len: u32,
}

impl Layout {
    /// 色表のバイト数。
    ///
    /// # 契約
    /// - 後: 項目の数 × 項目のバイト数 (あふれは飽和) @test(sake::guests imagelist::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 大きさは `header_of` が作ったもの (掛けるだけ)
    #[flux_rs::spec(fn(&Self) -> u32)]
    pub(in crate::win) const fn palette_bytes(&self) -> u32 {
        self.palette_len.saturating_mul(self.entry)
    }
}

/// 見出しの読み方の結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum Header {
    /// 読める DIB。
    Layout(Layout),
    /// 上から下の DIB (LoadBitmapA は NULL)。画素の行だけが逆に並ぶ。
    TopDown(Layout),
    /// Windows で測っていない形。
    Unmeasured(Gdi32Case),
}

/// 中身の `at` からの 16 ビット。
///
/// # 契約
/// - 拒む: 届かなければ `None`
/// - 後: リトルエンディアンの値
///
/// 篩型で絞らない: 位置はどの値でも (届かなければ None)
#[flux_rs::spec(fn(&[u8], usize) -> Option<u32>)]
fn half(bytes: &[u8], at: usize) -> Option<u32> {
    read_le(bytes, at, 2)
}

/// 中身の `at` からの 32 ビット。
///
/// # 契約
/// - 拒む: 届かなければ `None`
/// - 後: リトルエンディアンの値
///
/// 篩型で絞らない: 位置はどの値でも (届かなければ None)
#[flux_rs::spec(fn(&[u8], usize) -> Option<u32>)]
fn word(bytes: &[u8], at: usize) -> Option<u32> {
    read_le(bytes, at, 4)
}

/// 詰めた DIB の見出し (色表やマスクの前まで、BITMAPINFOHEADER なら 52 バイトまで) `head` の読み方。
///
/// # 契約
/// - 拒む: 見出しが短ければ `Unmeasured`
/// - 後: 見出しの大きさ 40 と 12 だけを読み、planes 1、ビット数と圧縮の組 (1・4・8 の BI_RGB、8 の RLE8、4 の RLE4、16・24・32 の BI_RGB、16・32 の BI_BITFIELDS)、色表の項目の数が 2^ビット数以下、8 ビットより広い形で biClrUsed 0、正の幅と 0 でない高さ、16M 画素以下、RLE は 0 でない biSizeImage のものを `Layout` にする。負の高さは絶対値の高さで同じ規則の `TopDown` @kani(packed_header_rules)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u8]) -> Header)]
pub(in crate::win) fn header_of(head: &[u8]) -> Header {
    let Some(size) = word(head, 0) else { return Header::Unmeasured(Gdi32Case::PackedHeaderShort) };
    let fields = match size {
        INFO => info_fields(head),
        CORE => core_fields(head),
        _ => return Header::Unmeasured(Gdi32Case::PackedHeaderSize),
    };
    let Some(Fields { width, height, planes, bits, compression, used, image }) = fields else {
        return Header::Unmeasured(Gdi32Case::PackedHeaderShort);
    };
    if planes != 1 {
        return Header::Unmeasured(Gdi32Case::PackedPlanes);
    }
    let Ok(width) = u32::try_from(width) else {
        return Header::Unmeasured(Gdi32Case::PackedSize);
    };
    let (top_down, height) = (height < 0, height.unsigned_abs());
    if width == 0 || height == 0 || u64::from(width).saturating_mul(u64::from(height)) > MAX_PIXELS {
        return Header::Unmeasured(Gdi32Case::PackedSize);
    }
    let masks = || {
        let words = [word(head, 40)?, word(head, 44)?, word(head, 48)?];
        Masks::from_words(words)
    };
    let coding = match (bits, compression) {
        (1 | 4 | 8, 0) => Coding::Indexed(bits),
        (8, 1) => Coding::Rle8,
        (4, 2) => Coding::Rle4,
        (16, 0) => Coding::Fields16(Masks::RGB555),
        (24, 0) => Coding::Rgb24,
        (32, 0) => Coding::Rgb32,
        (16, 3) => match masks() {
            Some(found) => Coding::Fields16(found),
            None => return Header::Unmeasured(Gdi32Case::PackedMasks),
        },
        (32, 3) => match masks() {
            Some(found) => Coding::Fields32(found),
            None => return Header::Unmeasured(Gdi32Case::PackedMasks),
        },
        _ => return Header::Unmeasured(Gdi32Case::PackedFormat),
    };
    let indexed = bits <= 8;
    let full = 1u32 << bits.min(8);
    let palette_len = match (indexed, used) {
        (true, 0) => full,
        (true, count) if count <= full => count,
        (false, 0) => 0,
        (true | false, _) => return Header::Unmeasured(Gdi32Case::PackedColorsUsed),
    };
    let entry = if size == CORE { 3 } else { 4 };
    let fields_len = if compression == 3 { 12 } else { 0 };
    let palette_at = size.saturating_add(fields_len);
    let bits_at = palette_at.saturating_add(palette_len.saturating_mul(entry));
    let stride = width.saturating_mul(bits).saturating_add(31).checked_div(32).unwrap_or(0).saturating_mul(4);
    let bits_len = match coding {
        Coding::Rle8 | Coding::Rle4 if image == 0 => return Header::Unmeasured(Gdi32Case::PackedRleSize),
        Coding::Rle8 | Coding::Rle4 => image,
        Coding::Indexed(_) | Coding::Fields16(_) | Coding::Rgb24 | Coding::Rgb32 | Coding::Fields32(_) => stride.saturating_mul(height),
    };
    let layout = Layout { width, height, coding, palette_at, palette_len, entry, bits_at, bits_len };
    if top_down { Header::TopDown(layout) } else { Header::Layout(layout) }
}

/// 見出しの値。
struct Fields {
    width: i32,
    height: i32,
    planes: u32,
    bits: u32,
    compression: u32,
    used: u32,
    image: u32,
}

/// BITMAPINFOHEADER の値。
///
/// # 契約
/// - 拒む: 40 バイトに足りなければ `None`
/// - 後: 幅・高さ・planes・ビット数・圧縮・biClrUsed・biSizeImage
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u8]) -> Option<Fields>)]
fn info_fields(head: &[u8]) -> Option<Fields> {
    Some(Fields {
        width: word(head, 4)?.cast_signed(),
        height: word(head, 8)?.cast_signed(),
        planes: half(head, 12)?,
        bits: half(head, 14)?,
        compression: word(head, 16)?,
        used: word(head, 32)?,
        image: word(head, 20)?,
    })
}

/// BITMAPCOREHEADER の値 (幅と高さは符号の無い 16 ビット、圧縮は無い)。
///
/// # 契約
/// - 拒む: 12 バイトに足りなければ `None`
/// - 後: 幅・高さ・planes・ビット数、圧縮 0・色の数 0・画像の大きさ 0
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u8]) -> Option<Fields>)]
fn core_fields(head: &[u8]) -> Option<Fields> {
    Some(Fields {
        width: i32::try_from(half(head, 4)?).ok()?,
        height: i32::try_from(half(head, 6)?).ok()?,
        planes: half(head, 8)?,
        bits: half(head, 10)?,
        compression: 0,
        used: 0,
        image: 0,
    })
}

/// 装置のビットマップの画素 (上の行から) と、各画素の残すバイト。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::win) struct Pixels {
    /// 色。
    pub(in crate::win) colors: Vec<Rgb>,
    /// 32 ビットの BI_RGB の上の 8 ビット (他の形式は `None`)。
    pub(in crate::win) spare: Option<Vec<u8>>,
}

impl Pixels {
    /// 幅 `width` の行の順を裏返した画素。
    ///
    /// # 契約
    /// - 後: 上の行と下の行を入れ替えた色と残すバイト @test(sake::guests bmpmake::the_default_host_matches_windows)
    /// - 変える: なし
    ///
    /// 篩型で絞らない: 幅はどの値でも (0 は 1 と同じ)
    #[flux_rs::spec(fn(Self, usize) -> Self)]
    pub(in crate::win) fn flipped(self, width: usize) -> Pixels {
        let mut colors = Vec::with_capacity(self.colors.len());
        for row in self.colors.chunks(width.max(1)).rev() {
            colors.extend_from_slice(row);
        }
        let spare = self.spare.map(|kept| {
            let mut tops = Vec::with_capacity(kept.len());
            for row in kept.chunks(width.max(1)).rev() {
                tops.extend_from_slice(row);
            }
            tops
        });
        Pixels { colors, spare }
    }
}

/// 色表の `index` 番目の色。
///
/// # 契約
/// - 拒む: 色表の外か中身に届かなければ `None`
/// - 後: 項目の青・緑・赤
///
/// 篩型で絞らない: 番号はどの値でも (届かなければ None)
#[flux_rs::spec(fn(&Layout, &[u8], u32) -> Option<Rgb>)]
fn color(layout: &Layout, bytes: &[u8], index: u32) -> Option<Rgb> {
    if index >= layout.palette_len {
        return None;
    }
    let at = usize::try_from(layout.palette_at.checked_add(index.checked_mul(layout.entry)?)?).ok()?;
    let [blue, green, red] = [*bytes.get(at)?, *bytes.get(at.checked_add(1)?)?, *bytes.get(at.checked_add(2)?)?];
    Some(Rgb { red, green, blue })
}

/// 見出し `layout` の、中身 `bytes` のうちの画素のバイトと、幅と高さ。
///
/// # 契約
/// - 拒む: 中身が画素の終わりに届かなければ `None`
/// - 後: 見出しの言う場所と長さの切れ端と、画素の数での幅と高さ @test(sake::guests loadbitmap::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&Layout, &[u8]) -> Option<(&[u8], usize, usize)>)]
fn pixel_bytes<'a>(layout: &Layout, bytes: &'a [u8]) -> Option<(&'a [u8], usize, usize)> {
    let start = usize::try_from(layout.bits_at).ok()?;
    let len = usize::try_from(layout.bits_len).ok()?;
    let bits = bytes.get(start..start.checked_add(len)?)?;
    Some((bits, usize::try_from(layout.width).ok()?, usize::try_from(layout.height).ok()?))
}

/// 見出し `layout` の、中身 `bytes` (先頭から画素の終わりまで) の画素。
///
/// # 契約
/// - 拒む: 中身が画素の終わりに届かないか、色表の外の番号の画素は `None`
/// - 後: 上の行からの幅 × 高さの色。番号は色表の色、マスクは `Widen::Repeat` で広げ (8 ビットより広いチャンネルは上の 8 ビット)、RLE は符号の通りに書き、書かれない画素は黒。32 ビットの BI_RGB だけ残すバイトを返す @test(sake::guests loadbitmap::the_default_host_matches_windows) @kani(packed_rle_rules)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&Layout, &[u8]) -> Option<Pixels>)]
pub(in crate::win) fn decode(layout: &Layout, bytes: &[u8]) -> Option<Pixels> {
    let (bits, width, height) = pixel_bytes(layout, bytes)?;
    let count = width.checked_mul(height)?;
    let black = Rgb { red: 0, green: 0, blue: 0 };
    match layout.coding {
        Coding::Rle8 | Coding::Rle4 => {
            let nibbles = layout.coding == Coding::Rle4;
            let mut indexes = vec![None; count];
            expand_rle(bits, nibbles, width, height, &mut indexes);
            let mut colors = Vec::with_capacity(count);
            for row in indexes.chunks(width).rev() {
                for index in row {
                    colors.push(match index {
                        Some(index) => color(layout, bytes, u32::from(*index))?,
                        None => black,
                    });
                }
            }
            Some(Pixels { colors, spare: None })
        }
        Coding::Indexed(_) | Coding::Fields16(_) | Coding::Rgb24 | Coding::Rgb32 | Coding::Fields32(_) => {
            let stride = bits.len().checked_div(height)?;
            let mut colors = Vec::with_capacity(count);
            let mut spare = Vec::new();
            for row in bits.chunks(stride).rev() {
                for x in 0..width {
                    let (pixel, kept) = packed_pixel(layout, bytes, row, x)?;
                    colors.push(pixel);
                    if layout.coding == Coding::Rgb32 {
                        spare.push(kept);
                    }
                }
            }
            Some(Pixels { colors, spare: (layout.coding == Coding::Rgb32).then_some(spare) })
        }
    }
}

/// 見出し `layout` の、中身 `bytes` の画素のうち、色のマスクの外のビットが立っているもの (上の行から)。
///
/// # 契約
/// - 拒む: 中身が画素の終わりに届かなければ `None`
/// - 後: 幅 × 高さの、16 ビットと 32 ビットの画素の値にマスクの外のビットがあるか。他の形は全て偽 @test(sake::guests dibmono::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&Layout, &[u8]) -> Option<Vec<bool>>)]
pub(in crate::win) fn unused_bits(layout: &Layout, bytes: &[u8]) -> Option<Vec<bool>> {
    let (masks, size) = match layout.coding {
        Coding::Fields16(masks) => (masks, 2usize),
        Coding::Fields32(masks) => (masks, 4),
        Coding::Rgb32 => (Masks::RGB888, 4),
        Coding::Indexed(_) | Coding::Rle8 | Coding::Rle4 | Coding::Rgb24 => (Masks::RGB888, 0),
    };
    let (bits, width, height) = pixel_bytes(layout, bytes)?;
    if size == 0 {
        return Some(vec![false; width.checked_mul(height)?]);
    }
    let [red, green, blue] = masks.words();
    let stride = bits.len().checked_div(height)?;
    let mut unused = Vec::with_capacity(width.checked_mul(height)?);
    for row in bits.chunks(stride.max(1)).rev() {
        for x in 0..width {
            unused.push(read_le(row, x.checked_mul(size)?, size)? & !(red | green | blue) != 0);
        }
    }
    Some(unused)
}

/// 行 `row` の `x` 番目の画素の色と、残すバイト (32 ビットの BI_RGB の上の 8 ビット、他は 0)。
///
/// # 契約
/// - 拒む: 行に届かないか色表の外の番号は `None`
/// - 後: `decode` の画素の規則の色
///
/// 篩型で絞らない: 位置はどの値でも (届かなければ None)
#[flux_rs::spec(fn(&Layout, &[u8], &[u8], usize) -> Option<(Rgb, u8)>)]
fn packed_pixel(layout: &Layout, bytes: &[u8], row: &[u8], x: usize) -> Option<(Rgb, u8)> {
    let channels = |masks: Masks, raw: u32| {
        let [red, green, blue] = masks.unpack(raw, Widen::Repeat);
        Rgb { red, green, blue }
    };
    match layout.coding {
        Coding::Indexed(bits) => {
            let per = usize::try_from(8u32.checked_div(bits)?).ok()?;
            let byte = *row.get(x.checked_div(per)?)?;
            let shift = 8u32.checked_sub(bits.checked_mul(u32::try_from(x.checked_rem(per)?).ok()?.checked_add(1)?)?)?;
            let index = (u32::from(byte) >> shift) & 1u32.checked_shl(bits)?.checked_sub(1)?;
            Some((color(layout, bytes, index)?, 0))
        }
        Coding::Fields16(masks) => Some((channels(masks, read_le(row, x.checked_mul(2)?, 2)?), 0)),
        Coding::Rgb24 => Some((channels(Masks::RGB888, read_le(row, x.checked_mul(3)?, 3)?), 0)),
        Coding::Rgb32 => {
            let raw = read_le(row, x.checked_mul(4)?, 4)?;
            let [.., kept] = raw.to_le_bytes();
            Some((channels(Masks::RGB888, raw), kept))
        }
        Coding::Fields32(masks) => Some((channels(masks, read_le(row, x.checked_mul(4)?, 4)?), 0)),
        Coding::Rle8 | Coding::Rle4 => None,
    }
}

/// 連長符号 `code` (4 ビットなら `nibbles`) を、幅 `width`・高さ `height` の、下の行からの番号の並び `indexes` に書く。
/// 符号の終わり (EOB) か、符号が尽きるか、行が画像の上を超えたところで止まる。画像の外の画素は書かない (行の右の外へ
/// 出る値は読まずに位置だけ進める。絶対の値の符号の途中で符号が尽きても、右の外なら止まらない)。
///
/// # 契約
/// - 後: 連続 (数・値) はその数の画素に値 (4 ビットは上と下のにぶるを交互に) を、0・0 は次の行の左端へ、0・1 は終わり、0・2・dx・dy は右へ dx・上へ dy 進み、0・n (3 以上) は続く n 個の値 (2 バイトの境へ揃える) を書く @kani(packed_rle_rules) @test(sake::guests loadbitmap::the_default_host_matches_windows)
/// - 変える: indexes
///
/// 篩型で絞らない: 位置と長さはどの値でも (届かなければ止まる)
#[flux_rs::spec(fn(&[u8], bool, usize, usize, &mut [Option<u8>]))]
pub(in crate::win) fn expand_rle(code: &[u8], nibbles: bool, width: usize, height: usize, indexes: &mut [Option<u8>]) {
    let (mut x, mut y, mut at) = (0usize, 0usize, 0usize);
    let value = |byte: u8, k: usize| if !nibbles { byte } else if k.is_multiple_of(2) { byte >> 4 } else { byte & 0xF };
    while y < height {
        let (Some(&count), Some(&data)) = (code.get(at), code.get(at.saturating_add(1))) else { return };
        at = at.saturating_add(2);
        match (count, data) {
            (0, 0) => {
                x = 0;
                y = y.saturating_add(1);
            }
            (0, 1) => return,
            (0, 2) => {
                let (Some(&dx), Some(&dy)) = (code.get(at), code.get(at.saturating_add(1))) else { return };
                at = at.saturating_add(2);
                x = x.saturating_add(usize::from(dx));
                y = y.saturating_add(usize::from(dy));
            }
            (0, n) => {
                let n = usize::from(n);
                for k in 0..n.min(width.saturating_sub(x)) {
                    let source = if nibbles { at.saturating_add(k / 2) } else { at.saturating_add(k) };
                    let Some(&byte) = code.get(source) else { return };
                    put_index(indexes, width, x.saturating_add(k), y, value(byte, k));
                }
                x = x.saturating_add(n);
                let used = if nibbles { n.div_ceil(2) } else { n };
                at = at.saturating_add(used.saturating_add(used % 2));
            }
            (n, byte) => {
                let n = usize::from(n);
                for k in 0..n.min(width.saturating_sub(x)) {
                    put_index(indexes, width, x.saturating_add(k), y, value(byte, k));
                }
                x = x.saturating_add(n);
            }
        }
    }
}

/// 画像の中なら (`x`, `y`) に番号 `index` を書く。
///
/// # 契約
/// - 後: `x` < `width` で並びの中なら書き、外なら何もしない
/// - 変える: indexes
///
/// 篩型で絞らない: 位置はどの値でも (外なら書かない)
#[flux_rs::spec(fn(&mut [Option<u8>], usize, usize, usize, u8))]
fn put_index(indexes: &mut [Option<u8>], width: usize, x: usize, y: usize, index: u8) {
    if x >= width {
        return;
    }
    if let Some(slot) = y.checked_mul(width).and_then(|row| row.checked_add(x)).and_then(|at| indexes.get_mut(at)) {
        *slot = Some(index);
    }
}
