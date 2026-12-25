//! DirectDraw の面の画素の規則: 行の幅、矩形の検査、塗りつぶし、転送 (拡大と縮小、転送元の
//! 色のキー)。
//!
//! ここはゲストのメモリに触れない。呼び出し側が面のメモリから行の帯を読み、ここで画素を書き換え、
//! 書き戻す。規則は Windows 実機の出力 (guest/ddraw.golden) で確かめる。

use crate::win::geom::Point;
use crate::win::pixels::{self, Masks};

/// 面の画素の形式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// 32 ビット、赤 0xFF0000・緑 0xFF00・青 0xFF (上の 8 ビットは色に使わない)。
    Rgb32,
    /// 16 ビット、赤 0xF800・緑 0x7E0・青 0x1F。
    Rgb565,
    /// 8 ビット、色表の番号。
    Indexed8,
}

impl Format {
    /// 一画素のバイト数。
    ///
    /// # 契約
    /// - 後: 32 ビットは 4、8 ビットの索引は 1 @test(planes_address_each_pixel_once)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(Self) -> u32)]
    pub const fn bytes(self) -> u32 {
        match self {
            Format::Rgb32 => 4,
            Format::Rgb565 => 2,
            Format::Indexed8 => 1,
        }
    }

    /// 生の画素の値のうち、メモリに書くビット。
    ///
    /// # 契約
    /// - 後: 32 ビットは 0xFFFF_FFFF、8 ビットの索引は 0xFF @test(planes_address_each_pixel_once)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(Self) -> u32)]
    pub const fn mask(self) -> u32 {
        match self {
            Format::Rgb32 => 0xFFFF_FFFF,
            Format::Rgb565 => 0xFFFF,
            Format::Indexed8 => 0xFF,
        }
    }

    /// 一画素のビット数 (DDPIXELFORMAT の dwRGBBitCount)。
    ///
    /// # 契約
    /// - 後: 一画素のバイト数の 8 倍 @test(planes_address_each_pixel_once)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(Self) -> u32)]
    pub const fn bits(self) -> u32 {
        self.bytes().saturating_mul(8)
    }

    /// 赤・緑・青の色マスク (DDPIXELFORMAT の欄)。色表の番号なら全て 0。
    ///
    /// # 契約
    /// - 後: `masks` の赤・緑・青、色表の番号なら 0 @test(planes_address_each_pixel_once)
    #[must_use]
    ///
    /// 篩型で絞らない: 語はどの値でも (読み書きするか返すだけ)
    #[flux_rs::spec(fn(Self) -> [u32; 3])]
    pub const fn mask_words(self) -> [u32; 3] {
        match self.masks() {
            Some(masks) => masks.words(),
            None => [0; 3],
        }
    }

    /// 色マスク。色表の番号なら `None`。
    ///
    /// # 契約
    /// - 拒む: 8 ビットの索引なら `None` @test(planes_address_each_pixel_once)
    /// - 後: 32 ビットは 8-8-8、16 ビットは 5-6-5、8 ビットの索引は `None` @test(planes_address_each_pixel_once)
    #[must_use]
    pub const fn masks(self) -> Option<Masks> {
        match self {
            Format::Rgb32 => Some(Masks::RGB888),
            Format::Rgb565 => Some(Masks::RGB565),
            Format::Indexed8 => None,
        }
    }
}


/// 面の矩形 (左上を含み、右下を含まない)。
pub type Rect = crate::win::geom::Rect<i32>;

/// 面の画素の並び (上の行から)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plane {
    width: u32,
    height: u32,
    pitch: u32,
    format: Format,
}

impl Plane {
    /// DirectDraw の面。行の幅は一行の画素のバイト数を 8 の倍数に切り上げた数 (実機: 33 画素の
    /// 32 ビットは 136、13 画素の 8 ビットは 16、64 画素の 32 ビットは 256)。大きさが 0 か、
    /// 全体のバイト数が 32 ビットに収まらなければ `None`。
    ///
    /// # 契約
    /// - 拒む: 大きさが 0 か、全体のバイト数が 32 ビットに収まらなければ `None` @test(planes_address_each_pixel_once)
    /// - 後: 行の幅が一行のバイト数を 8 の倍数に切り上げた数の面 @test(pitches_round_rows_up_to_eight_bytes)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(u32, u32, Format) -> Option<Plane>)]
    pub fn surface(width: u32, height: u32, format: Format) -> Option<Plane> {
        let row = width.checked_mul(format.bytes())?;
        let pitch = row.checked_add(7)? & !7;
        Plane::with_pitch(width, height, pitch, format)
    }

    /// ビデオメモリ側の DirectDraw の面。行の幅は一行の画素のバイト数を 128 の倍数に切り上げた数
    /// (実機: 2 画素・8 画素の 32 ビットは 128、40 画素は 256 — ddver.golden の pitch0-3。
    /// SYSTEMMEMORY の面は 8 の倍数 — ddlock.golden)。
    ///
    /// # 契約
    /// - 拒む: 大きさが 0 か、全体のバイト数が 32 ビットに収まらなければ `None`
    /// - 後: 行の幅が一行のバイト数を 128 の倍数に切り上げた数の面 @test(sake::guests ddver::the_default_host_matches_windows)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(u32, u32, Format) -> Option<Plane>)]
    pub fn video(width: u32, height: u32, format: Format) -> Option<Plane> {
        let row = width.checked_mul(format.bytes())?;
        let pitch = row.checked_add(127)? & !127;
        Plane::with_pitch(width, height, pitch, format)
    }

    /// 行の間に隙間の無い並び (ウィンドウの面)。
    ///
    /// # 契約
    /// - 拒む: 大きさが 0 か、全体のバイト数が 32 ビットに収まらなければ `None` @test(planes_address_each_pixel_once)
    /// - 後: 行の幅が一行のバイト数の面 @test(planes_address_each_pixel_once)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(u32, u32, Format) -> Option<Plane>)]
    pub fn packed(width: u32, height: u32, format: Format) -> Option<Plane> {
        Plane::with_pitch(width, height, width.checked_mul(format.bytes())?, format)
    }

    /// # 契約
    /// - 拒む: 大きさが 0 か、行の幅と高さの積が 32 ビットに収まらなければ `None`
    /// - 後: その大きさ・行の幅・形式の面
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(u32, u32, u32, Format) -> Option<Plane>)]
    fn with_pitch(width: u32, height: u32, pitch: u32, format: Format) -> Option<Plane> {
        if width == 0 || height == 0 {
            return None;
        }
        pitch.checked_mul(height)?;
        Some(Plane { width, height, pitch, format })
    }

    /// 幅 (画素)。
    ///
    /// # 契約
    /// - 後: 幅 (画素) @test(planes_address_each_pixel_once)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(Self) -> u32)]
    pub const fn width(self) -> u32 {
        self.width
    }

    /// 高さ (行)。
    ///
    /// # 契約
    /// - 後: 高さ (行) @test(planes_address_each_pixel_once)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(Self) -> u32)]
    pub const fn height(self) -> u32 {
        self.height
    }

    /// 行の幅 (バイト)。
    ///
    /// # 契約
    /// - 後: 行の幅 (バイト) @test(pitches_round_rows_up_to_eight_bytes)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(Self) -> u32)]
    pub const fn pitch(self) -> u32 {
        self.pitch
    }

    /// 画素の形式。
    ///
    /// # 契約
    /// - 後: 画素の形式 @test(planes_address_each_pixel_once)
    #[must_use]
    pub const fn format(self) -> Format {
        self.format
    }

    /// 全体のバイト数。
    ///
    /// # 契約
    /// - 後: 行の幅と高さの積 (作るときに収まると確かめてある) @test(pitches_round_rows_up_to_eight_bytes)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(Self) -> u32)]
    pub const fn bytes(self) -> u32 {
        self.pitch.wrapping_mul(self.height)
    }

    /// 面の全体の矩形。
    ///
    /// # 契約
    /// - 後: 左上が原点で、面と同じ大きさの矩形 @test(planes_address_each_pixel_once)
    #[must_use]
    pub fn bounds(self) -> Rect {
        Rect::at(0, 0, self.width, self.height).unwrap_or(Rect { left: 0, top: 0, right: 0, bottom: 0 })
    }

    /// 矩形が空でなく、面の中に収まるか。
    ///
    /// # 契約
    /// - 後: 矩形が空でなく、四辺が面の中に収まれば真 @test(planes_address_each_pixel_once)
    #[must_use]
    pub fn contains(self, rect: Rect) -> bool {
        rect.width().is_some()
            && rect.height().is_some()
            && rect.left >= 0
            && rect.top >= 0
            && i64::from(rect.right) <= i64::from(self.width)
            && i64::from(rect.bottom) <= i64::from(self.height)
    }

    /// 画素 (x, y) の先頭からのバイトの位置。
    ///
    /// # 契約
    /// - 拒む: 面の外の画素なら `None` @test(planes_address_each_pixel_once)
    /// - 後: 画素ごとに異なり、画素のバイト数だけの余地を全体の中に残す位置 @test(planes_address_each_pixel_once)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(Self, u32, u32) -> Option<u32>)]
    pub fn offset(self, x: u32, y: u32) -> Option<u32> {
        if x >= self.width || y >= self.height {
            return None;
        }
        y.checked_mul(self.pitch)?.checked_add(x.checked_mul(self.format.bytes())?)
    }

    /// 行 `top..bottom` の帯: 先頭からのバイトの位置と、帯だけの並び。
    ///
    /// # 契約
    /// - 拒む: 空の範囲か、下が面の高さを超えれば `None` @test(planes_address_each_pixel_once)
    /// - 後: 上の行の先頭の位置と、幅と行の幅を保って高さを範囲の行の数にした面 @test(planes_address_each_pixel_once)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(Self, u32, u32) -> Option<(u32, Plane)>)]
    pub fn band(self, top: u32, bottom: u32) -> Option<(u32, Plane)> {
        if top >= bottom || bottom > self.height {
            return None;
        }
        Some((top.checked_mul(self.pitch)?, Plane { height: bottom.checked_sub(top)?, ..self }))
    }

    /// 画素の生の値を読む。
    ///
    /// # 契約
    /// - 拒む: 面の外の画素か、バイト列が足りなければ `None` @test(planes_address_each_pixel_once)
    /// - 後: その画素の生の値 (最後に `put` した値の形式のビット) @test(planes_address_each_pixel_once)
    #[must_use]
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
    #[flux_rs::spec(fn(Self, &[u8], u32, u32) -> Option<u32>)]
    pub fn get(self, bytes: &[u8], x: u32, y: u32) -> Option<u32> {
        let at = usize::try_from(self.offset(x, y)?).ok()?;
        pixels::read_le(bytes, at, usize::try_from(self.format.bytes()).ok()?)
    }

    /// 画素の生の値を書く。
    ///
    /// # 契約
    /// - 拒む: 面の外の画素か、バイト列が足りなければ `None` (何も書かない) @test(planes_address_each_pixel_once)
    /// - 後: その画素のバイトだけに、値の形式のビットを書く @test(planes_address_each_pixel_once)
    /// - 変える: bytes
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(Self, &mut [u8], u32, u32, u32) -> Option<()>)]
    pub fn put(self, bytes: &mut [u8], x: u32, y: u32, raw: u32) -> Option<()> {
        let at = usize::try_from(self.offset(x, y)?).ok()?;
        pixels::write_le(bytes, at, usize::try_from(self.format.bytes()).ok()?, raw)
    }
}

/// 面の中の矩形 `rect` を生の値 `raw` で塗る (DDBLT_COLORFILL)。値はそのまま画素に書く。
///
/// # 契約
/// - 拒む: 矩形が空か面の外にはみ出せば何も書かずに `None`。バイト列が面より短ければ、書けたところまで書いて `None` @test(transfers_refuse_what_they_cannot_do)
/// - 後: 矩形の中の画素だけを値の形式のビットにし、ほかのバイトを変えない @test(fills_change_only_the_rectangle)
/// - 変える: bytes
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&mut [u8], Plane, Rect, u32) -> Option<()>)]
pub fn fill(bytes: &mut [u8], plane: Plane, rect: Rect, raw: u32) -> Option<()> {
    if !plane.contains(rect) {
        return None;
    }
    let value = raw & plane.format.mask();
    for y in u32::try_from(rect.top).ok()?..u32::try_from(rect.bottom).ok()? {
        for x in u32::try_from(rect.left).ok()?..u32::try_from(rect.right).ok()? {
            plane.put(bytes, x, y, value)?;
        }
    }
    Some(())
}

/// 拡大か縮小の写像。転送先の番号 `i` の画素が、転送元のどの画素から来るか。
///
/// 実機の規則 (kikizake dd8 の 150 件あまりの測定で確認):
/// - 等倍は同じ番号。
/// - 拡大 (転送先が大きい) は ((2i+1)×元 − 1) ÷ (2×先) の切り捨て。
/// - 縮小は整数の商と剰余に分けた誤差拡散。商を step・剰余を rem として、
///   step÷2 の切り捨て + i×step + (先÷2 の切り捨て + i×rem) ÷ 先 の切り捨て。
///
/// # 契約
/// - 拒む: どちらかが 0 なら `None` @test(transfers_refuse_what_they_cannot_do)
/// - 後: 転送元の画素の番号 (転送元の大きさより小さい) @test(transfers_repeat_pixels)
#[must_use]
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u32, u32, u32) -> Option<u32>)]
pub fn scale_index(from: u32, to: u32, i: u32) -> Option<u32> {
    if from == 0 || to == 0 {
        return None;
    }
    let (from, to, i) = (u64::from(from), u64::from(to), u64::from(i));
    let index = if to > from {
        // 拡大: 転送先の画素の中心に写る転送元の画素。ちょうど整数に載るときは一つ手前 (実機: dd8 の stretchx)。
        let twice = i.checked_mul(2)?.checked_add(1)?.checked_mul(from)?.checked_sub(1)?;
        twice.checked_div(to.checked_mul(2)?)?
    } else {
        // 縮小 (等倍を含む): 整数の商 step と剰余 rem の誤差拡散。誤差は 先÷2 の切り捨てから始まる (実機: dd8 の stretchx)。
        let (step, rem) = (from.checked_div(to)?, from.checked_rem(to)?);
        let crossed = (to.checked_div(2)?).checked_add(i.checked_mul(rem)?)?.checked_div(to)?;
        (step.checked_div(2)?).checked_add(i.checked_mul(step)?)?.checked_add(crossed)?
    };
    u32::try_from(index).ok().filter(|&index| u64::from(index) < from)
}

/// 一つの転送。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Transfer {
    /// 転送元の矩形。
    pub from: Rect,
    /// 転送先の矩形。
    pub to: Rect,
    /// 転送元の色のキー (この値の画素は書かない)。
    pub key: Option<u32>,
}

/// 転送元の矩形を転送先の矩形へ写す。大きさが違えば `scale_index` の規則で拡大か縮小をする
/// (実機: kikizake dd8)。形式の違う面、面の外の矩形は `None`。
///
/// # 契約
/// - 拒む: 形式が違う、矩形が面の外なら何も書かずに `None`。バイト列が面より短ければ、書けたところまで書いて `None` @test(transfers_refuse_what_they_cannot_do)
/// - 後: 転送先の各画素を、転送元の (左上 + `scale_index` の番号) の画素にする。色のキーと同じ画素と矩形の外は変えない @test(transfers_repeat_pixels)
/// - 変える: dst
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&mut [u8], Plane, &[u8], Plane, Transfer, Option<&[Rect]>) -> Option<()>)]
pub fn copy(dst: &mut [u8], dst_plane: Plane, src: &[u8], src_plane: Plane, transfer: Transfer, clip: Option<&[Rect]>) -> Option<()> {
    let Transfer { from, to, key } = transfer;
    if dst_plane.format != src_plane.format || !dst_plane.contains(to) || !src_plane.contains(from) {
        return None;
    }
    stretch(dst, dst_plane, Point { x: 0, y: 0 }, src, src_plane, Transfer { from, to, key }, clip)
}

/// 転送元の矩形を転送先の矩形へ `scale_index` の規則で写した画のうち、面に入る部分だけを書く。面の左上の画素は、転送先の座標の
/// `corner` にある。転送先の矩形は面よりどれだけ大きくても (画面の外へ出ても) よく、面の外の画素は計算しない。
///
/// # 契約
/// - 拒む: 形式が違う、転送元の矩形が面の外、転送先の矩形が空なら何も書かずに `None`。バイト列が面より短ければ、書けたところまで書いて `None` @test(a_part_of_a_transfer_matches_the_whole)
/// - 後: 面の各画素のうち転送先の矩形に入るものは、矩形の全体へ写したときと同じ画素。色のキーと同じ画素、クリップの矩形の外、転送先の矩形の外は変えない @test(a_part_of_a_transfer_matches_the_whole)
/// - 変える: dst
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&mut [u8], Plane, Point<i32>, &[u8], Plane, Transfer, Option<&[Rect]>) -> Option<()>)]
pub fn stretch(dst: &mut [u8], dst_plane: Plane, corner: Point<i32>, src: &[u8], src_plane: Plane, transfer: Transfer, clip: Option<&[Rect]>) -> Option<()> {
    let Transfer { from, to, key } = transfer;
    if dst_plane.format != src_plane.format || !src_plane.contains(from) {
        return None;
    }
    let (src_left, src_top) = (u32::try_from(from.left).ok()?, u32::try_from(from.top).ok()?);
    let (sw, sh) = (from.width()?, from.height()?);
    let (dw, dh) = (to.width()?, to.height()?);
    let Some(part) = to.overlap(dst_plane.bounds().moved(corner.x, corner.y)?) else { return Some(()) };
    for y in part.top..part.bottom {
        let sy = src_top.checked_add(scale_index(sh, dh, distance(to.top, y)?)?)?;
        let row = distance(corner.y, y)?;
        for x in part.left..part.right {
            let sx = src_left.checked_add(scale_index(sw, dw, distance(to.left, x)?)?)?;
            let value = src_plane.get(src, sx, sy)?;
            // クリップの矩形があるとき、どれかに入る画素だけを写す (実機: ddclip)。
            let inside = clip.is_none_or(|rects| rects.iter().any(|rect| x >= rect.left && x < rect.right && y >= rect.top && y < rect.bottom));
            if key != Some(value) && inside {
                dst_plane.put(dst, distance(corner.x, x)?, row, value)?;
            }
        }
    }
    Some(())
}

/// 座標 `from` から `to` までの隔たり。
///
/// # 契約
/// - 拒む: `to` が `from` より小さければ `None` @kani(ddraw_distances_cover_every_coordinate)
/// - 後: `to` - `from` (32 ビットの全ての座標の組で正しい) @kani(ddraw_distances_cover_every_coordinate)
///
/// 篩型で絞らない: 座標はどの値でも (届かなければ None で返す全関数)
#[flux_rs::spec(fn(i32, i32) -> Option<u32>)]
pub(super) const fn distance(from: i32, to: i32) -> Option<u32> {
    if to < from { None } else { Some(to.abs_diff(from)) }
}

/// 矩形の中の 32 ビットの画素の上の 8 ビットを 0 にする。
///
/// # 契約
/// - 拒む: 矩形が面の外か、バイト列が足りなければ `None`
/// - 後: 矩形の中の画素の上の 8 ビットは 0。色と、矩形の外は変えない @test(high_bits_are_found_only_in_the_rectangle)
/// - 変える: bytes
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&mut [u8], Plane, Rect) -> Option<()>)]
pub fn clear_high_bits(bytes: &mut [u8], plane: Plane, rect: Rect) -> Option<()> {
    if !plane.contains(rect) {
        return None;
    }
    for y in u32::try_from(rect.top).ok()?..u32::try_from(rect.bottom).ok()? {
        for x in u32::try_from(rect.left).ok()?..u32::try_from(rect.right).ok()? {
            let color = plane.get(bytes, x, y)? & 0x00FF_FFFF;
            plane.put(bytes, x, y, color)?;
        }
    }
    Some(())
}

/// 矩形の中に、上の 8 ビットが 0 でない 32 ビットの画素があるか。
///
/// # 契約
/// - 後: 矩形に負の辺があれば真。そうでなければ 32 ビットの面で、矩形の中に上の 8 ビットが 0 でない画素か読めない画素があれば真 @test(high_bits_are_found_only_in_the_rectangle)
#[must_use]
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u8], Plane, Rect) -> bool)]
pub fn has_high_bits(bytes: &[u8], plane: Plane, rect: Rect) -> bool {
    let (Ok(left), Ok(top), Ok(right), Ok(bottom)) =
        (u32::try_from(rect.left), u32::try_from(rect.top), u32::try_from(rect.right), u32::try_from(rect.bottom))
    else {
        return true;
    };
    plane.format == Format::Rgb32
        && (top..bottom).any(|y| (left..right).any(|x| plane.get(bytes, x, y).is_none_or(|value| value >> 24 != 0)))
}
