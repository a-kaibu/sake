//! 見出しと色の表の読み取り。

use super::*;

/// 読んだ見出し。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Header {
    /// 見出しの長さ。
    pub(super) len: usize,
    /// 画素の始まり。
    pub(super) pixels: usize,
    /// 幅。
    pub(super) width: i32,
    /// 高さ。負なら上の行から並ぶ。
    pub(super) height: i32,
    pub(super) bits: u16,
    /// 0 は詰めた画素、1 と 2 は連長圧縮、3 はビットの欄。
    pub(super) compression: u32,
    /// 1 メートルの画素の数。
    pub(super) density: [u32; 2],
    /// パレットの色の数。0 は全て。
    pub(super) used: u32,
}

impl Header {
    /// 見出しを読む。
    ///
    /// # 契約
    /// - 拒む: 見出しの途中で終われば `Short`、見出しの長さが 12 でも 40 以上でもなければ `Unmeasured` @test(broken_bitmaps_answer_as_windows)
    /// - 後: 見出しの値 @test(bitmaps_match_the_measured_rules)
    pub(super) fn read(data: &[u8]) -> Result<Header, Unread> {
        let short = Unread::Fault(Fault::Short);
        let pixels = usize::try_from(dword(data, 10).ok_or(short)?).map_err(|_| short)?;
        let len = usize::try_from(dword(data, 14).ok_or(short)?).map_err(|_| short)?;
        if data.len().saturating_sub(FILE_HEADER) < len {
            return Err(short);
        }
        let half = |at: usize| word(data, at).ok_or(short);
        let whole = |at: usize| dword(data, at).ok_or(short);
        if len == 12 {
            return Ok(Header { len, pixels, width: i32::from(half(18)?), height: i32::from(half(20)?), bits: half(24)?, compression: 0, density: [0, 0], used: 0 });
        }
        if len < 40 {
            return Err(Unread::Unmeasured);
        }
        Ok(Header {
            len,
            pixels,
            width: whole(18)?.cast_signed(),
            height: whole(22)?.cast_signed(),
            bits: half(28)?,
            compression: whole(30)?,
            density: [whole(38)?, whole(42)?],
            used: whole(46)?,
        })
    }

    /// 絵の大きさ。
    ///
    /// # 契約
    /// - 拒む: 幅が 0 以下、高さが 0、1 画素を 32 ビット以上とした行と絵が 2^31 に届けば `Header` @kani(bitmap_sizes_are_bounded)
    /// - 後: 幅と、符号の無い高さ @kani(bitmap_sizes_are_bounded)
    pub(crate) fn size(width: i32, height: i32, bits: u16) -> Result<Size, Fault> {
        let deep = u32::from(bits).max(32);
        let (Ok(width), down) = (u32::try_from(width), height.unsigned_abs()) else { return Err(Fault::Header) };
        if width == 0 || down == 0 || width > 0x7fff_fff8 / deep.at_least_one() {
            return Err(Fault::Header);
        }
        let row = width.wrapping_mul(deep).div_ceil(32).wrapping_mul(4);
        if down >= 0x7fff_ffff / row.at_least_one() {
            return Err(Fault::Header);
        }
        Ok(Size { width, height: down })
    }
}

/// 画素より前の中身。
pub(super) struct Front {
    pub(super) header: Header,
    pub(super) size: Size,
    /// ビットの欄の絵の欄。
    pub(super) fields: Option<Fields>,
    /// パレットの色。
    pub(super) palette: Vec<u32>,
    /// パレットの終わりの位置。
    pub(super) after: usize,
}

/// 見出し、大きさ、ビットの欄、パレットを読む。
///
/// # 契約
/// - 拒む: [`Header::read`]・[`Header::size`]・[`fields`]・[`palette`] の拒むもの @test(broken_bitmaps_answer_as_windows)
/// - 後: 画素より前の中身 @test(bitmaps_match_the_measured_rules)
pub(super) fn front(data: &[u8]) -> Result<Front, Unread> {
    let header = Header::read(data)?;
    let size = Header::size(header.width, header.height, header.bits)?;
    let fields = if header.compression == 3 { Some(fields(data, header.len)?) } else { None };
    let (palette, after) = palette(data, header)?;
    Ok(Front { header, size, fields, palette, after })
}

/// 赤・緑・青・透明度のビットの欄。
///
/// # 契約
/// - 拒む: 欄の途中で終われば `Unmeasured`
/// - 後: 見出しの 54 バイト目からの欄。透明度の欄は長い見出しだけが持つ (無ければ 0) @test(bitmaps_match_the_measured_rules)
pub(super) fn fields(data: &[u8], header: usize) -> Result<Fields, Unread> {
    let at = |place: usize| dword(data, place).ok_or(Unread::Unmeasured);
    Ok([at(54)?, at(58)?, at(62)?, if header >= 108 { at(66)? } else { 0 }])
}

/// パレットの色 (不透明)。
///
/// # 契約
/// - 拒む: パレットの途中で終われば `Unmeasured`
/// - 後: 8 ビット以下の絵の色。使う数が 0 か多すぎればビット数の全ての色、8 ビットを超える絵は空。それと、パレットの終わりの位置 @test(bitmaps_match_the_measured_rules)
pub(super) fn palette(data: &[u8], header: Header) -> Result<(Vec<u32>, usize), Unread> {
    let mut colors = Vec::new();
    let every = 1_u32.wrapping_shl(u32::from(header.bits));
    let count = if header.used == 0 || header.used > every { every } else { header.used };
    let entry = if header.len == 12 { 3_usize } else { 4 };
    let after = if header.len == 40 && header.compression == 3 { 12 } else { 0 };
    let mut at = FILE_HEADER.saturating_add(header.len).saturating_add(after);
    if header.bits > 8 {
        return Ok((colors, at));
    }
    for _ in 0..count {
        let [blue, green, red] = data.get(at..).and_then(|rest| rest.first_chunk::<3>()).copied().ok_or(Unread::Unmeasured)?;
        colors.push(u32::from_le_bytes([blue, green, red, 255]));
        at = at.saturating_add(entry);
    }
    Ok((colors, at))
}
