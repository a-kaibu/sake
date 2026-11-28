//! DirectDraw の面の画素の規則: 行の幅、矩形の検査、塗りつぶし、転送 (整数倍の拡大と転送元の
//! 色のキー)。
//!
//! ここはゲストのメモリに触れない。呼び出し側が面のメモリから行の帯を読み、ここで画素を書き換え、
//! 書き戻す。規則は Windows 実機の出力 (guest/ddraw.golden) で確かめる。

/// 面の画素の形式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// 32 ビット、赤 0xFF0000・緑 0xFF00・青 0xFF (上の 8 ビットは色に使わない)。
    Rgb32,
    /// 8 ビット、色表の番号。
    Indexed8,
}

impl Format {
    /// 一画素のバイト数。
    #[must_use]
    pub const fn bytes(self) -> u32 {
        match self {
            Format::Rgb32 => 4,
            Format::Indexed8 => 1,
        }
    }

    /// 生の画素の値のうち、メモリに書くビット。
    #[must_use]
    pub const fn mask(self) -> u32 {
        match self {
            Format::Rgb32 => 0xFFFF_FFFF,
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
    #[must_use]
    pub fn width(self) -> Option<u32> {
        u32::try_from(i64::from(self.right).checked_sub(i64::from(self.left))?).ok().filter(|width| *width > 0)
    }

    /// 高さ。空か裏返しなら `None`。
    #[must_use]
    pub fn height(self) -> Option<u32> {
        u32::try_from(i64::from(self.bottom).checked_sub(i64::from(self.top))?).ok().filter(|height| *height > 0)
    }

    /// 左上と大きさから。
    #[must_use]
    pub fn at(left: u32, top: u32, width: u32, height: u32) -> Option<Rect> {
        let left = i32::try_from(left).ok()?;
        let top = i32::try_from(top).ok()?;
        Some(Rect { left, top, right: left.checked_add(i32::try_from(width).ok()?)?, bottom: top.checked_add(i32::try_from(height).ok()?)? })
    }

    /// 二つの矩形の共通部分。空なら `None`。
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
    #[must_use]
    pub fn surface(width: u32, height: u32, format: Format) -> Option<Plane> {
        let row = width.checked_mul(format.bytes())?;
        let pitch = row.checked_add(7)? & !7;
        Plane::with_pitch(width, height, pitch, format)
    }

    /// 行の間に隙間の無い並び (ウィンドウの面)。
    #[must_use]
    pub fn packed(width: u32, height: u32, format: Format) -> Option<Plane> {
        Plane::with_pitch(width, height, width.checked_mul(format.bytes())?, format)
    }

    fn with_pitch(width: u32, height: u32, pitch: u32, format: Format) -> Option<Plane> {
        if width == 0 || height == 0 {
            return None;
        }
        pitch.checked_mul(height)?;
        Some(Plane { width, height, pitch, format })
    }

    /// 幅 (画素)。
    #[must_use]
    pub const fn width(self) -> u32 {
        self.width
    }

    /// 高さ (行)。
    #[must_use]
    pub const fn height(self) -> u32 {
        self.height
    }

    /// 行の幅 (バイト)。
    #[must_use]
    pub const fn pitch(self) -> u32 {
        self.pitch
    }

    /// 画素の形式。
    #[must_use]
    pub const fn format(self) -> Format {
        self.format
    }

    /// 全体のバイト数。
    #[must_use]
    pub const fn bytes(self) -> u32 {
        self.pitch.wrapping_mul(self.height)
    }

    /// 面の全体の矩形。
    #[must_use]
    pub fn bounds(self) -> Rect {
        Rect::at(0, 0, self.width, self.height).unwrap_or(Rect { left: 0, top: 0, right: 0, bottom: 0 })
    }

    /// 矩形が空でなく、面の中に収まるか。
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
    #[must_use]
    pub fn offset(self, x: u32, y: u32) -> Option<u32> {
        if x >= self.width || y >= self.height {
            return None;
        }
        y.checked_mul(self.pitch)?.checked_add(x.checked_mul(self.format.bytes())?)
    }

    /// 行 `top..bottom` の帯: 先頭からのバイトの位置と、帯だけの並び。
    #[must_use]
    pub fn band(self, top: u32, bottom: u32) -> Option<(u32, Plane)> {
        if top >= bottom || bottom > self.height {
            return None;
        }
        Some((top.checked_mul(self.pitch)?, Plane { height: bottom.checked_sub(top)?, ..self }))
    }

    /// 画素の生の値を読む。
    #[must_use]
    pub fn get(self, bytes: &[u8], x: u32, y: u32) -> Option<u32> {
        let at = usize::try_from(self.offset(x, y)?).ok()?;
        match self.format {
            Format::Rgb32 => {
                let mut four = [0u8; 4];
                four.copy_from_slice(bytes.get(at..at.checked_add(4)?)?);
                Some(u32::from_le_bytes(four))
            }
            Format::Indexed8 => bytes.get(at).copied().map(u32::from),
        }
    }

    /// 画素の生の値を書く。
    pub fn put(self, bytes: &mut [u8], x: u32, y: u32, raw: u32) -> Option<()> {
        let at = usize::try_from(self.offset(x, y)?).ok()?;
        match self.format {
            Format::Rgb32 => bytes.get_mut(at..at.checked_add(4)?)?.copy_from_slice(&raw.to_le_bytes()),
            Format::Indexed8 => {
                let [low, ..] = raw.to_le_bytes();
                *bytes.get_mut(at)? = low;
            }
        }
        Some(())
    }
}

/// 面の中の矩形 `rect` を生の値 `raw` で塗る (DDBLT_COLORFILL)。値はそのまま画素に書く。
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

/// 転送の倍率。転送先の大きさが転送元の大きさの整数倍のときだけ決まる (等倍は 1)。
#[must_use]
pub fn ratio(from: u32, to: u32) -> Option<u32> {
    if from == 0 || to == 0 || !to.is_multiple_of(from) {
        return None;
    }
    to.checked_div(from)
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

/// 転送元の矩形を転送先の矩形へ写す。転送先の大きさが転送元の整数倍なら、各画素を縦横に
/// 倍率の数だけ繰り返す (実機: 16×12 を 32×24 へ)。形式の違う面、面の外の矩形、整数倍でない
/// 大きさは `None`。
pub fn copy(dst: &mut [u8], dst_plane: Plane, src: &[u8], src_plane: Plane, transfer: Transfer) -> Option<()> {
    let Transfer { from, to, key } = transfer;
    if dst_plane.format != src_plane.format || !dst_plane.contains(to) || !src_plane.contains(from) {
        return None;
    }
    let rx = ratio(from.width()?, to.width()?)?;
    let ry = ratio(from.height()?, to.height()?)?;
    let (left, top) = (u32::try_from(to.left).ok()?, u32::try_from(to.top).ok()?);
    let (src_left, src_top) = (u32::try_from(from.left).ok()?, u32::try_from(from.top).ok()?);
    for y in top..u32::try_from(to.bottom).ok()? {
        let sy = src_top.checked_add(y.checked_sub(top)?.checked_div(ry)?)?;
        for x in left..u32::try_from(to.right).ok()? {
            let sx = src_left.checked_add(x.checked_sub(left)?.checked_div(rx)?)?;
            let value = src_plane.get(src, sx, sy)?;
            if key != Some(value) {
                dst_plane.put(dst, x, y, value)?;
            }
        }
    }
    Some(())
}

/// 矩形の中に、上の 8 ビットが 0 でない 32 ビットの画素があるか。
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
