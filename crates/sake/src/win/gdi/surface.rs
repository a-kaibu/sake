//! DIB の画素の規則: 行の並びと幅、生の画素と色 (COLORREF) の変換、三項の ROP。
//!
//! ここはゲストのメモリに触れない。呼び出し側が DIB のメモリから行の帯を読み、ここで画素を
//! 書き換え、書き戻す。規則は Windows 実機の出力 (guest/gdi.golden) で確かめる。

/// 画素の形式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Depth {
    /// 8 ビット、色表の番号。
    Indexed8,
    /// 16 ビット、5-5-5 (上の 1 ビットは色に使わない)。
    Rgb555,
    /// 24 ビット、青・緑・赤の順の 3 バイト。
    Rgb24,
    /// 32 ビット、青・緑・赤・上の 8 ビット。
    Rgb32,
}

impl Depth {
    /// BITMAPINFOHEADER の biBitCount から。扱わない数なら `None`。
    #[must_use]
    pub const fn from_bits(bits: u16) -> Option<Depth> {
        match bits {
            8 => Some(Depth::Indexed8),
            16 => Some(Depth::Rgb555),
            24 => Some(Depth::Rgb24),
            32 => Some(Depth::Rgb32),
            _ => None,
        }
    }

    /// 一画素のビット数。
    #[must_use]
    pub const fn bits(self) -> u16 {
        match self {
            Depth::Indexed8 => 8,
            Depth::Rgb555 => 16,
            Depth::Rgb24 => 24,
            Depth::Rgb32 => 32,
        }
    }

    /// 一画素のバイト数。
    #[must_use]
    pub const fn bytes(self) -> usize {
        match self {
            Depth::Indexed8 => 1,
            Depth::Rgb555 => 2,
            Depth::Rgb24 => 3,
            Depth::Rgb32 => 4,
        }
    }

    /// 生の画素の値のうち、メモリに書くビット。
    const fn mask(self) -> u32 {
        match self {
            Depth::Indexed8 => 0xFF,
            Depth::Rgb555 => 0xFFFF,
            Depth::Rgb24 => 0x00FF_FFFF,
            Depth::Rgb32 => 0xFFFF_FFFF,
        }
    }
}

/// 色表の一つの色 (RGBQUAD)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Quad {
    /// 青。
    pub blue: u8,
    /// 緑。
    pub green: u8,
    /// 赤。
    pub red: u8,
    /// 予約のバイト (書かれたまま持つ)。
    pub reserved: u8,
}

impl Quad {
    /// メモリの 4 バイトから。
    #[must_use]
    pub const fn from_bytes([blue, green, red, reserved]: [u8; 4]) -> Quad {
        Quad { blue, green, red, reserved }
    }

    /// メモリの 4 バイト。
    #[must_use]
    pub const fn bytes(self) -> [u8; 4] {
        [self.blue, self.green, self.red, self.reserved]
    }

    const fn rgb(self) -> Rgb {
        Rgb { red: self.red, green: self.green, blue: self.blue }
    }
}

/// 色。COLORREF の上の 8 ビットが 0 のもの (PALETTEINDEX・PALETTERGB ではない)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb {
    /// 赤。
    pub red: u8,
    /// 緑。
    pub green: u8,
    /// 青。
    pub blue: u8,
}

impl Rgb {
    /// COLORREF から。上の 8 ビットが 0 でなければ `None`。
    #[must_use]
    pub fn from_colorref(value: u32) -> Option<Rgb> {
        let [red, green, blue, flags] = value.to_le_bytes();
        (flags == 0).then_some(Rgb { red, green, blue })
    }

    /// COLORREF (0x00BBGGRR)。
    #[must_use]
    pub fn colorref(self) -> u32 {
        u32::from_le_bytes([self.red, self.green, self.blue, 0])
    }

    /// 色表 `palette` の中で最も近い色の番号。距離は赤・緑・青の差の二乗の和、同じ距離なら
    /// 小さい番号。
    #[must_use]
    pub fn nearest(self, palette: &[Quad]) -> Option<u32> {
        let distance = |quad: &Quad| {
            let square = |a: u8, b: u8| u32::from(a.abs_diff(b)).saturating_mul(u32::from(a.abs_diff(b)));
            square(self.red, quad.red).saturating_add(square(self.green, quad.green)).saturating_add(square(self.blue, quad.blue))
        };
        let (index, _) = palette.iter().enumerate().min_by_key(|(index, quad)| (distance(quad), *index))?;
        u32::try_from(index).ok()
    }
}

/// 5 ビットの値を 8 ビットへ広げる (上の 3 ビットを下へ繰り返す)。
const fn widen5(value: u32) -> u8 {
    let value = value & 0x1F;
    let [low, ..] = ((value << 3) | (value >> 2)).to_le_bytes();
    low
}

/// 色を `depth` の生の画素にする。8 ビットは `palette` の最も近い色の番号。
#[must_use]
pub fn to_raw(color: Rgb, depth: Depth, palette: &[Quad]) -> Option<u32> {
    let (red, green, blue) = (u32::from(color.red), u32::from(color.green), u32::from(color.blue));
    match depth {
        Depth::Indexed8 => color.nearest(palette),
        Depth::Rgb555 => Some(((red >> 3) << 10) | ((green >> 3) << 5) | (blue >> 3)),
        Depth::Rgb24 | Depth::Rgb32 => Some((red << 16) | (green << 8) | blue),
    }
}

/// 生の画素の色。8 ビットは色表を引く (表の外の番号なら `None`)。上の 8 ビット (32 ビット) と
/// 上の 1 ビット (16 ビット) は色に含めない。
#[must_use]
pub fn from_raw(raw: u32, depth: Depth, palette: &[Quad]) -> Option<Rgb> {
    let [blue, green, red, _] = raw.to_le_bytes();
    match depth {
        Depth::Indexed8 => palette.get(usize::try_from(raw & 0xFF).ok()?).map(|quad| quad.rgb()),
        Depth::Rgb555 => Some(Rgb { red: widen5(raw >> 10), green: widen5(raw >> 5), blue: widen5(raw) }),
        Depth::Rgb24 | Depth::Rgb32 => Some(Rgb { red, green, blue }),
    }
}

/// 三項の ROP の番号 (ROP の値の 16..24 ビット) を、ブラシ `p`・転送元 `s`・転送先 `d` の
/// ビットごとに適用する。番号の第 (p<<2 | s<<1 | d) ビットが結果のビット。
#[must_use]
pub fn rop3(code: u8, p: u32, s: u32, d: u32) -> u32 {
    let pick = |set: bool, value: u32| if set { value } else { !value };
    (0u8..8)
        .filter(|index| (code >> index) & 1 != 0)
        .fold(0, |result, index| result | (pick(index & 4 != 0, p) & pick(index & 2 != 0, s) & pick(index & 1 != 0, d)))
}

/// ROP の番号が転送元を使うか。
#[must_use]
pub const fn uses_source(code: u8) -> bool {
    (code ^ (code >> 2)) & 0x33 != 0
}

/// ROP の番号がブラシを使うか。
#[must_use]
pub const fn uses_pattern(code: u8) -> bool {
    (code ^ (code >> 4)) & 0x0F != 0
}

/// 装置の座標の矩形 (右と下は含まない)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Area {
    /// 左。
    pub left: i64,
    /// 上。
    pub top: i64,
    /// 右。
    pub right: i64,
    /// 下。
    pub bottom: i64,
}

impl Area {
    /// 左上と大きさから。
    #[must_use]
    pub const fn at(x: i64, y: i64, width: i64, height: i64) -> Area {
        Area { left: x, top: y, right: x.saturating_add(width), bottom: y.saturating_add(height) }
    }

    /// 重なり。重ならなければ空の矩形。
    #[must_use]
    pub fn intersect(self, other: Area) -> Area {
        Area {
            left: self.left.max(other.left),
            top: self.top.max(other.top),
            right: self.right.min(other.right),
            bottom: self.bottom.min(other.bottom),
        }
    }

    /// 空か。
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.left >= self.right || self.top >= self.bottom
    }

    /// 点を含むか。
    #[must_use]
    pub const fn contains(self, x: i64, y: i64) -> bool {
        self.left <= x && x < self.right && self.top <= y && y < self.bottom
    }

    /// 平行に動かす。
    #[must_use]
    pub const fn shift(self, dx: i64, dy: i64) -> Area {
        Area {
            left: self.left.saturating_add(dx),
            top: self.top.saturating_add(dy),
            right: self.right.saturating_add(dx),
            bottom: self.bottom.saturating_add(dy),
        }
    }
}

impl Area {
    /// `cut` に重ならない部分 (互いに重ならない 4 つまでの矩形。上・下の帯と、その間の左・右)。
    #[must_use]
    pub fn subtract(self, cut: Area) -> Vec<Area> {
        let overlap = self.intersect(cut);
        if overlap.is_empty() {
            return if self.is_empty() { Vec::new() } else { vec![self] };
        }
        let pieces = [
            Area { left: self.left, top: self.top, right: self.right, bottom: overlap.top },
            Area { left: self.left, top: overlap.bottom, right: self.right, bottom: self.bottom },
            Area { left: self.left, top: overlap.top, right: overlap.left, bottom: overlap.bottom },
            Area { left: overlap.right, top: overlap.top, right: self.right, bottom: overlap.bottom },
        ];
        pieces.into_iter().filter(|piece| !piece.is_empty()).collect()
    }
}

/// 互いに重ならない空でない矩形の組 (更新の領域と描く範囲)。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Region(Vec<Area>);

impl Region {
    /// 一つの矩形の領域 (空なら空の領域)。
    #[must_use]
    pub fn rect(area: Area) -> Region {
        Region(if area.is_empty() { Vec::new() } else { vec![area] })
    }

    /// 矩形 (互いに重ならない)。
    #[must_use]
    pub fn areas(&self) -> &[Area] {
        &self.0
    }

    /// 空か。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// `area` を足す (既にある部分は足さない)。
    pub fn add(&mut self, area: Area) {
        let mut pieces = Region::rect(area).0;
        for existing in &self.0 {
            pieces = pieces.into_iter().flat_map(|piece| piece.subtract(*existing)).collect();
        }
        self.0.extend(pieces);
    }

    /// `area` との重なり。
    #[must_use]
    pub fn intersect(&self, area: Area) -> Region {
        Region(self.0.iter().map(|part| part.intersect(area)).filter(|part| !part.is_empty()).collect())
    }

    /// 二つの領域の重なり。
    #[must_use]
    pub fn intersect_region(&self, other: &Region) -> Region {
        Region(other.0.iter().flat_map(|area| self.intersect(*area).0).collect())
    }

    /// 囲む矩形。空なら `None`。
    #[must_use]
    pub fn bounds(&self) -> Option<Area> {
        let first = *self.0.first()?;
        Some(self.0.iter().fold(first, |all, area| Area {
            left: all.left.min(area.left),
            top: all.top.min(area.top),
            right: all.right.max(area.right),
            bottom: all.bottom.max(area.bottom),
        }))
    }

    /// 点を含むか。
    #[must_use]
    pub fn contains(&self, x: i64, y: i64) -> bool {
        self.0.iter().any(|area| area.contains(x, y))
    }
}

/// DIB の大きさと行の並び。作るときに行の幅と全体の大きさが 32 ビットに収まることを確かめる。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    width: u32,
    height: u32,
    top_down: bool,
    depth: Depth,
    stride: u32,
}

impl Layout {
    /// BITMAPINFOHEADER の幅と高さ (負なら上から下) から。幅が正でない、高さが 0、大きすぎる
    /// なら `None`。
    #[must_use]
    pub fn new(width: i32, height: i32, depth: Depth) -> Option<Layout> {
        let width = u32::try_from(width).ok().filter(|width| *width > 0)?;
        let rows = height.unsigned_abs();
        if rows == 0 {
            return None;
        }
        let bits = width.checked_mul(u32::from(depth.bits()))?.checked_add(31)?;
        let stride = (bits / 32).checked_mul(4)?;
        stride.checked_mul(rows)?;
        Some(Layout { width, height: rows, top_down: height < 0, depth, stride })
    }

    /// 幅 (画素)。
    #[must_use]
    pub const fn width(self) -> u32 {
        self.width
    }

    /// 高さ (画素、正)。
    #[must_use]
    pub const fn height(self) -> u32 {
        self.height
    }

    /// 画素の形式。
    #[must_use]
    pub const fn depth(self) -> Depth {
        self.depth
    }

    /// 一行のバイト数 (4 バイトの境へ揃える)。
    #[must_use]
    pub const fn stride(self) -> u32 {
        self.stride
    }

    /// 全体のバイト数。
    #[must_use]
    pub const fn bytes(self) -> u32 {
        self.stride.wrapping_mul(self.height)
    }

    /// 画面全体の矩形。
    #[must_use]
    pub fn bounds(self) -> Area {
        Area::at(0, 0, i64::from(self.width), i64::from(self.height))
    }

    /// 画面の行 `top..bottom` (上から数える) を含むメモリの帯: (先頭からの位置, バイト数)。
    #[must_use]
    pub fn band(self, top: u32, bottom: u32) -> Option<Band> {
        if top >= bottom || bottom > self.height {
            return None;
        }
        let first = if self.top_down { top } else { self.height.checked_sub(bottom)? };
        let rows = bottom.checked_sub(top)?;
        Some(Band { layout: self, top, bottom, left: 0, right: self.width, offset: first.checked_mul(self.stride)?, len: rows.checked_mul(self.stride)? })
    }

    /// 画面の行 `y` の列 `left..right` だけのメモリの帯 (行の他の画素は含まない)。
    #[must_use]
    pub fn span(self, y: u32, left: u32, right: u32) -> Option<Band> {
        if left >= right || right > self.width {
            return None;
        }
        let row = self.band(y, y.checked_add(1)?)?;
        let size = u32::try_from(self.depth.bytes()).ok()?;
        let offset = row.offset.checked_add(left.checked_mul(size)?)?;
        Some(Band { left, right, offset, len: right.checked_sub(left)?.checked_mul(size)?, ..row })
    }
}

/// メモリの連続した行の帯。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Band {
    layout: Layout,
    top: u32,
    bottom: u32,
    /// 帯が含む列 `left..right` (行の全体か、一行の一部)。
    left: u32,
    right: u32,
    /// DIB の先頭から帯の先頭までのバイト数。
    pub offset: u32,
    /// 帯のバイト数。
    pub len: u32,
}

impl Band {
    /// 帯の中の画素 (x, y) の位置 (y は画面の行)。帯の外なら `None`。
    fn at(self, x: u32, y: u32) -> Option<usize> {
        if x < self.left || x >= self.right || y < self.top || y >= self.bottom {
            return None;
        }
        let row = if self.layout.top_down { y.checked_sub(self.top)? } else { self.bottom.checked_sub(1)?.checked_sub(y)? };
        let column = x.checked_sub(self.left)?;
        let at = row.checked_mul(self.layout.stride)?.checked_add(column.checked_mul(u32::try_from(self.layout.depth.bytes()).ok()?)?)?;
        usize::try_from(at).ok()
    }

    /// 帯 `bytes` から画素 (x, y) の生の値を読む。
    #[must_use]
    pub fn get(self, bytes: &[u8], x: u32, y: u32) -> Option<u32> {
        let at = self.at(x, y)?;
        let part = bytes.get(at..at.checked_add(self.layout.depth.bytes())?)?;
        let mut word = [0u8; 4];
        word.get_mut(..part.len())?.copy_from_slice(part);
        Some(u32::from_le_bytes(word))
    }

    /// 帯 `bytes` の画素 (x, y) へ生の値を書く (形式の幅の外のビットは捨てる)。
    #[must_use]
    pub fn put(self, bytes: &mut [u8], x: u32, y: u32, raw: u32) -> Option<()> {
        let depth = self.layout.depth;
        let at = self.at(x, y)?;
        let word = (raw & depth.mask()).to_le_bytes();
        bytes.get_mut(at..at.checked_add(depth.bytes())?)?.copy_from_slice(word.get(..depth.bytes())?);
        Some(())
    }
}
