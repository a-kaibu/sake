//! DirectDraw の面の画素の規則: 行の幅、矩形の検査、塗りつぶし、転送 (拡大と縮小、転送元の
//! 色のキー)。
//!
//! ここはゲストのメモリに触れない。呼び出し側が面のメモリから行の帯を読み、ここで画素を書き換え、
//! 書き戻す。規則は Windows 実機の出力 (guest/ddraw.golden) で確かめる。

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
    /// - 前: なし
    /// - 後: 32 ビットは 4、8 ビットの索引は 1 @test(planes_address_each_pixel_once)
    #[must_use]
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
    /// - 前: なし
    /// - 後: 32 ビットは 0xFFFF_FFFF、8 ビットの索引は 0xFF @test(planes_address_each_pixel_once)
    #[must_use]
    pub const fn mask(self) -> u32 {
        match self {
            Format::Rgb32 => 0xFFFF_FFFF,
            Format::Rgb565 => 0xFFFF,
            Format::Indexed8 => 0xFF,
        }
    }
}

/// 面の矩形 (左上を含み、右下を含まない)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    /// 左。
    pub left: i32,
    /// 上。
    pub top: i32,
    /// 右。
    pub right: i32,
    /// 下。
    pub bottom: i32,
}

impl Rect {
    /// RECT の 16 バイトから。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 4 バイトずつ小さい端から読んだ左・上・右・下 @test(rectangles_follow_their_corners)
    #[must_use]
    pub fn from_bytes(bytes: [u8; 16]) -> Rect {
        let word = |at: usize| {
            let mut four = [0u8; 4];
            if let Some(part) = bytes.get(at..at.saturating_add(4)) {
                four.copy_from_slice(part);
            }
            i32::from_le_bytes(four)
        };
        Rect { left: word(0), top: word(4), right: word(8), bottom: word(12) }
    }

    /// 幅。空か裏返しなら `None`。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 右が左より大きくなければ `None` @test(rectangles_follow_their_corners)
    /// - 後: 右と左の差 @test(rectangles_follow_their_corners)
    #[must_use]
    pub fn width(self) -> Option<u32> {
        u32::try_from(i64::from(self.right).checked_sub(i64::from(self.left))?).ok().filter(|width| *width > 0)
    }

    /// 高さ。空か裏返しなら `None`。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 下が上より大きくなければ `None` @test(rectangles_follow_their_corners)
    /// - 後: 下と上の差 @test(rectangles_follow_their_corners)
    #[must_use]
    pub fn height(self) -> Option<u32> {
        u32::try_from(i64::from(self.bottom).checked_sub(i64::from(self.top))?).ok().filter(|height| *height > 0)
    }

    /// 左上と大きさから。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: どれかが 32 ビットの符号つきに収まらなければ `None` @test(rectangles_follow_their_corners)
    /// - 後: 左上が (left, top)、右下が大きさだけ足した点の矩形 @test(rectangles_follow_their_corners)
    #[must_use]
    pub fn at(left: u32, top: u32, width: u32, height: u32) -> Option<Rect> {
        let left = i32::try_from(left).ok()?;
        let top = i32::try_from(top).ok()?;
        Some(Rect { left, top, right: left.checked_add(i32::try_from(width).ok()?)?, bottom: top.checked_add(i32::try_from(height).ok()?)? })
    }

    /// 二つの矩形の共通部分。空なら `None`。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 共通の画素が無ければ `None` @test(rectangles_follow_their_corners)
    /// - 後: 両方に入る画素だけを持つ矩形 @test(rectangles_follow_their_corners)
    #[must_use]
    pub fn intersect(self, other: Rect) -> Option<Rect> {
        let rect = Rect {
            left: self.left.max(other.left),
            top: self.top.max(other.top),
            right: self.right.min(other.right),
            bottom: self.bottom.min(other.bottom),
        };
        rect.width()?;
        rect.height()?;
        Some(rect)
    }

    /// 平行に動かす。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: どれかの辺があふれれば `None` @test(rectangles_follow_their_corners)
    /// - 後: 四辺を (dx, dy) だけ動かした矩形 @test(rectangles_follow_their_corners)
    #[must_use]
    pub fn moved(self, dx: i32, dy: i32) -> Option<Rect> {
        Some(Rect {
            left: self.left.checked_add(dx)?,
            top: self.top.checked_add(dy)?,
            right: self.right.checked_add(dx)?,
            bottom: self.bottom.checked_add(dy)?,
        })
    }
}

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
    /// - 前: なし
    /// - 拒む: 大きさが 0 か、全体のバイト数が 32 ビットに収まらなければ `None` @test(planes_address_each_pixel_once)
    /// - 後: 行の幅が一行のバイト数を 8 の倍数に切り上げた数の面 @test(pitches_round_rows_up_to_eight_bytes)
    #[must_use]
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
    /// - 前: なし
    /// - 拒む: 大きさが 0 か、全体のバイト数が 32 ビットに収まらなければ `None`
    /// - 後: 行の幅が一行のバイト数を 128 の倍数に切り上げた数の面 @test(sake::ddver ddver::the_ddver_scenario_matches_windows)
    #[must_use]
    pub fn video(width: u32, height: u32, format: Format) -> Option<Plane> {
        let row = width.checked_mul(format.bytes())?;
        let pitch = row.checked_add(127)? & !127;
        Plane::with_pitch(width, height, pitch, format)
    }

    /// 行の間に隙間の無い並び (ウィンドウの面)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 大きさが 0 か、全体のバイト数が 32 ビットに収まらなければ `None` @test(planes_address_each_pixel_once)
    /// - 後: 行の幅が一行のバイト数の面 @test(planes_address_each_pixel_once)
    #[must_use]
    pub fn packed(width: u32, height: u32, format: Format) -> Option<Plane> {
        Plane::with_pitch(width, height, width.checked_mul(format.bytes())?, format)
    }

    /// # 契約
    /// - 前: なし
    /// - 拒む: 大きさが 0 か、行の幅と高さの積が 32 ビットに収まらなければ `None`
    /// - 後: その大きさ・行の幅・形式の面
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
    /// - 前: なし
    /// - 後: 幅 (画素) @test(planes_address_each_pixel_once)
    #[must_use]
    pub const fn width(self) -> u32 {
        self.width
    }

    /// 高さ (行)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 高さ (行) @test(planes_address_each_pixel_once)
    #[must_use]
    pub const fn height(self) -> u32 {
        self.height
    }

    /// 行の幅 (バイト)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 行の幅 (バイト) @test(pitches_round_rows_up_to_eight_bytes)
    #[must_use]
    pub const fn pitch(self) -> u32 {
        self.pitch
    }

    /// 画素の形式。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 画素の形式 @test(planes_address_each_pixel_once)
    #[must_use]
    pub const fn format(self) -> Format {
        self.format
    }

    /// 全体のバイト数。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 行の幅と高さの積 (作るときに収まると確かめてある) @test(pitches_round_rows_up_to_eight_bytes)
    #[must_use]
    pub const fn bytes(self) -> u32 {
        self.pitch.wrapping_mul(self.height)
    }

    /// 面の全体の矩形。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 左上が原点で、面と同じ大きさの矩形 @test(planes_address_each_pixel_once)
    #[must_use]
    pub fn bounds(self) -> Rect {
        Rect::at(0, 0, self.width, self.height).unwrap_or(Rect { left: 0, top: 0, right: 0, bottom: 0 })
    }

    /// 矩形が空でなく、面の中に収まるか。
    ///
    /// # 契約
    /// - 前: なし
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
    /// - 前: なし
    /// - 拒む: 面の外の画素なら `None` @test(planes_address_each_pixel_once)
    /// - 後: 画素ごとに異なり、画素のバイト数だけの余地を全体の中に残す位置 @test(planes_address_each_pixel_once)
    #[must_use]
    pub fn offset(self, x: u32, y: u32) -> Option<u32> {
        if x >= self.width || y >= self.height {
            return None;
        }
        y.checked_mul(self.pitch)?.checked_add(x.checked_mul(self.format.bytes())?)
    }

    /// 行 `top..bottom` の帯: 先頭からのバイトの位置と、帯だけの並び。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 空の範囲か、下が面の高さを超えれば `None` @test(planes_address_each_pixel_once)
    /// - 後: 上の行の先頭の位置と、幅と行の幅を保って高さを範囲の行の数にした面 @test(planes_address_each_pixel_once)
    #[must_use]
    pub fn band(self, top: u32, bottom: u32) -> Option<(u32, Plane)> {
        if top >= bottom || bottom > self.height {
            return None;
        }
        Some((top.checked_mul(self.pitch)?, Plane { height: bottom.checked_sub(top)?, ..self }))
    }

    /// 画素の生の値を読む。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 面の外の画素か、バイト列が足りなければ `None` @test(planes_address_each_pixel_once)
    /// - 後: その画素の生の値 (最後に `put` した値の形式のビット) @test(planes_address_each_pixel_once)
    #[must_use]
    pub fn get(self, bytes: &[u8], x: u32, y: u32) -> Option<u32> {
        let at = usize::try_from(self.offset(x, y)?).ok()?;
        match self.format {
            Format::Rgb32 => {
                let mut four = [0u8; 4];
                four.copy_from_slice(bytes.get(at..at.checked_add(4)?)?);
                Some(u32::from_le_bytes(four))
            }
            Format::Rgb565 => {
                let mut two = [0u8; 2];
                two.copy_from_slice(bytes.get(at..at.checked_add(2)?)?);
                Some(u32::from(u16::from_le_bytes(two)))
            }
            Format::Indexed8 => bytes.get(at).copied().map(u32::from),
        }
    }

    /// 画素の生の値を書く。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 面の外の画素か、バイト列が足りなければ `None` (何も書かない) @test(planes_address_each_pixel_once)
    /// - 後: その画素のバイトだけに、値の形式のビットを書く @test(planes_address_each_pixel_once)
    /// - 変える: bytes
    pub fn put(self, bytes: &mut [u8], x: u32, y: u32, raw: u32) -> Option<()> {
        let at = usize::try_from(self.offset(x, y)?).ok()?;
        match self.format {
            Format::Rgb32 => bytes.get_mut(at..at.checked_add(4)?)?.copy_from_slice(&raw.to_le_bytes()),
            Format::Rgb565 => {
                let [low, high, ..] = raw.to_le_bytes();
                bytes.get_mut(at..at.checked_add(2)?)?.copy_from_slice(&[low, high]);
            }
            Format::Indexed8 => {
                let [low, ..] = raw.to_le_bytes();
                *bytes.get_mut(at)? = low;
            }
        }
        Some(())
    }
}

/// 面の中の矩形 `rect` を生の値 `raw` で塗る (DDBLT_COLORFILL)。値はそのまま画素に書く。
///
/// # 契約
/// - 前: なし
/// - 拒む: 矩形が空か面の外にはみ出せば何も書かずに `None`。バイト列が面より短ければ、書けたところまで書いて `None` @test(transfers_refuse_what_they_cannot_do)
/// - 後: 矩形の中の画素だけを値の形式のビットにし、ほかのバイトを変えない @test(fills_change_only_the_rectangle)
/// - 変える: bytes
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
/// - 前: なし
/// - 拒む: どちらかが 0 なら `None` @test(transfers_refuse_what_they_cannot_do)
/// - 後: 転送元の画素の番号 (転送元の大きさより小さい) @test(transfers_repeat_pixels)
#[must_use]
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
/// - 前: なし
/// - 拒む: 形式が違う、矩形が面の外なら何も書かずに `None`。バイト列が面より短ければ、書けたところまで書いて `None` @test(transfers_refuse_what_they_cannot_do)
/// - 後: 転送先の各画素を、転送元の (左上 + `scale_index` の番号) の画素にする。色のキーと同じ画素と矩形の外は変えない @test(transfers_repeat_pixels)
/// - 変える: dst
pub fn copy(dst: &mut [u8], dst_plane: Plane, src: &[u8], src_plane: Plane, transfer: Transfer, clip: Option<&[Rect]>) -> Option<()> {
    let Transfer { from, to, key } = transfer;
    if dst_plane.format != src_plane.format || !dst_plane.contains(to) || !src_plane.contains(from) {
        return None;
    }
    let (left, top) = (u32::try_from(to.left).ok()?, u32::try_from(to.top).ok()?);
    let (src_left, src_top) = (u32::try_from(from.left).ok()?, u32::try_from(from.top).ok()?);
    let (sw, sh) = (from.width()?, from.height()?);
    let (dw, dh) = (to.width()?, to.height()?);
    for y in top..u32::try_from(to.bottom).ok()? {
        let sy = src_top.checked_add(scale_index(sh, dh, y.checked_sub(top)?)?)?;
        for x in left..u32::try_from(to.right).ok()? {
            let sx = src_left.checked_add(scale_index(sw, dw, x.checked_sub(left)?)?)?;
            let value = src_plane.get(src, sx, sy)?;
            // クリップの矩形があるとき、どれかに入る画素だけを写す (実機: ddclip)。
            let inside = match clip {
                None => true,
                Some(rects) => {
                    let (xi, yi) = (i32::try_from(x).ok()?, i32::try_from(y).ok()?);
                    rects.iter().any(|rect| xi >= rect.left && xi < rect.right && yi >= rect.top && yi < rect.bottom)
                }
            };
            if key != Some(value) && inside {
                dst_plane.put(dst, x, y, value)?;
            }
        }
    }
    Some(())
}

/// 矩形の中に、上の 8 ビットが 0 でない 32 ビットの画素があるか。
///
/// # 契約
/// - 前: なし
/// - 後: 矩形に負の辺があれば真。そうでなければ 32 ビットの面で、矩形の中に上の 8 ビットが 0 でない画素か読めない画素があれば真 @test(high_bits_are_found_only_in_the_rectangle)
#[must_use]
pub fn has_high_bits(bytes: &[u8], plane: Plane, rect: Rect) -> bool {
    let (Ok(left), Ok(top), Ok(right), Ok(bottom)) =
        (u32::try_from(rect.left), u32::try_from(rect.top), u32::try_from(rect.right), u32::try_from(rect.bottom))
    else {
        return true;
    };
    plane.format == Format::Rgb32
        && (top..bottom).any(|y| (left..right).any(|x| plane.get(bytes, x, y).is_none_or(|value| value >> 24 != 0)))
}
