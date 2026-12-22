//! DIB の画素の規則: 行の並びと幅、生の画素と色 (COLORREF) の変換、三項の ROP。
//!
//! ここはゲストのメモリに触れない。呼び出し側が DIB のメモリから行の帯を読み、ここで画素を
//! 書き換え、書き戻す。規則は Windows 実機の出力 (guest/gdi.golden) で確かめる。

use core::ops::Range;

use crate::win::geom::Rect;
use crate::win::pixels::{self, Masks, Widen};

/// 画素の形式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Depth {
    /// 1 ビット、色表の番号 (バイトの上のビットから詰まる)。
    Indexed1,
    /// 4 ビット、色表の番号 (バイトの上のにぶるから詰まる)。
    Indexed4,
    /// 8 ビット、色表の番号。
    Indexed8,
    /// 16 ビット、5-5-5 (上の 1 ビットは色に使わない)。
    Rgb555,
    /// 16 ビット、5-6-5 (BI_BITFIELDS のマスク 0xF800・0x07E0・0x001F)。
    Rgb565,
    /// 24 ビット、青・緑・赤の順の 3 バイト。
    Rgb24,
    /// 32 ビット、青・緑・赤・上の 8 ビット。
    Rgb32,
}

impl Depth {
    /// BITMAPINFOHEADER の biBitCount から。扱わない数なら `None`。
    ///
    /// # 契約
    /// - 拒む: 1・4・8・16・24・32 以外なら `None` @test(depths_name_their_bits)
    /// - 後: そのビット数の形式 @test(depths_name_their_bits)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(u16) -> Option<Depth>)]
    pub const fn from_bits(bits: u16) -> Option<Depth> {
        match bits {
            1 => Some(Depth::Indexed1),
            4 => Some(Depth::Indexed4),
            8 => Some(Depth::Indexed8),
            16 => Some(Depth::Rgb555),
            24 => Some(Depth::Rgb24),
            32 => Some(Depth::Rgb32),
            _ => None,
        }
    }

    /// 一画素のビット数。
    ///
    /// # 契約
    /// - 後: 1・4・8・16・24・32 (`from_bits` の逆) @test(depths_name_their_bits)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(Self) -> u16)]
    pub const fn bits(self) -> u16 {
        match self {
            Depth::Indexed1 => 1,
            Depth::Indexed4 => 4,
            Depth::Indexed8 => 8,
            Depth::Rgb555 | Depth::Rgb565 => 16,
            Depth::Rgb24 => 24,
            Depth::Rgb32 => 32,
        }
    }

    /// 一画素のバイト数。
    ///
    /// # 契約
    /// - 後: ビット数の 8 分の 1 @test(depths_name_their_bits)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(Self) -> usize)]
    pub const fn bytes(self) -> usize {
        match self {
            Depth::Indexed1 | Depth::Indexed4 => 0,
            Depth::Indexed8 => 1,
            Depth::Rgb555 | Depth::Rgb565 => 2,
            Depth::Rgb24 => 3,
            Depth::Rgb32 => 4,
        }
    }

    /// 画素がバイトの境に揃わない形式 (1・4 ビット) なら真。
    ///
    /// # 契約
    /// - 後: 一画素のビット数が 8 を割り切らない (8 未満の) 形式なら真 @test(depths_name_their_bits)
    #[must_use]
    pub const fn packed(self) -> bool {
        matches!(self, Depth::Indexed1 | Depth::Indexed4)
    }

    /// 生の画素の値のうち、メモリに書くビット。
    ///
    /// # 契約
    /// - 後: 一画素のバイト数の幅の、全てのビットが立った値
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(Self) -> u32)]
    const fn mask(self) -> u32 {
        match self {
            Depth::Indexed1 => 0x1,
            Depth::Indexed4 => 0xF,
            Depth::Indexed8 => 0xFF,
            Depth::Rgb555 | Depth::Rgb565 => 0xFFFF,
            Depth::Rgb24 => 0x00FF_FFFF,
            Depth::Rgb32 => 0xFFFF_FFFF,
        }
    }

    /// 色マスク。色表の番号の形式なら `None`。
    ///
    /// # 契約
    /// - 拒む: 色表の番号の形式なら `None` @test(colors_round_trip)
    /// - 後: 16 ビットは 5-5-5 か 5-6-5、24・32 ビットは 8-8-8、色表の番号は `None` @test(colors_round_trip)
    #[must_use]
    pub const fn masks(self) -> Option<Masks> {
        match self {
            Depth::Indexed1 | Depth::Indexed4 | Depth::Indexed8 => None,
            Depth::Rgb555 => Some(Masks::RGB555),
            Depth::Rgb565 => Some(Masks::RGB565),
            Depth::Rgb24 | Depth::Rgb32 => Some(Masks::RGB888),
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
    ///
    /// # 契約
    /// - 後: 青・緑・赤・予約の順の 4 バイトの色 @test(depths_name_their_bits)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn([u8; 4]) -> Quad)]
    pub const fn from_bytes([blue, green, red, reserved]: [u8; 4]) -> Quad {
        Quad { blue, green, red, reserved }
    }

    /// メモリの 4 バイト。
    ///
    /// # 契約
    /// - 後: 青・緑・赤・予約の順の 4 バイト (`from_bytes` の逆) @test(depths_name_their_bits)
    #[must_use]
    ///
    /// 篩型で絞らない: 語はどの値でも (読み書きするか返すだけ)
    #[flux_rs::spec(fn(Self) -> [u8; 4])]
    pub const fn bytes(self) -> [u8; 4] {
        [self.blue, self.green, self.red, self.reserved]
    }

    /// # 契約
    /// - 後: 予約のバイトを除いた赤・緑・青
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
    ///
    /// # 契約
    /// - 拒む: 上の 8 ビットが 0 でなければ `None` @test(depths_name_their_bits)
    /// - 後: 下から赤・緑・青のバイトの色 @test(colors_round_trip)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(u32) -> Option<Rgb>)]
    pub fn from_colorref(value: u32) -> Option<Rgb> {
        let [red, green, blue, flags] = value.to_le_bytes();
        (flags == 0).then_some(Rgb { red, green, blue })
    }

    /// COLORREF (0x00BBGGRR)。
    ///
    /// # 契約
    /// - 後: 0x00BBGGRR (`from_colorref` の逆) @test(colors_round_trip)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(Self) -> u32)]
    pub const fn colorref(self) -> u32 {
        u32::from_le_bytes([self.red, self.green, self.blue, 0])
    }

    /// 色表 `palette` の中で最も近い色の番号。距離は赤・緑・青の差の二乗の和、同じ距離なら
    /// 小さい番号。
    ///
    /// # 契約
    /// - 拒む: 色表が空なら `None` @test(the_nearest_color_is_nearest)
    /// - 後: 赤・緑・青の差の二乗の和が最も小さく、同じなら最も小さい番号 @test(the_nearest_color_is_nearest)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(Self, &[Quad]) -> Option<u32>)]
    pub fn nearest(self, palette: &[Quad]) -> Option<u32> {
        let distance = |quad: &Quad| {
            let square = |a: u8, b: u8| u32::from(a.abs_diff(b)).saturating_mul(u32::from(a.abs_diff(b)));
            square(self.red, quad.red).saturating_add(square(self.green, quad.green)).saturating_add(square(self.blue, quad.blue))
        };
        let (index, _) = palette.iter().enumerate().min_by_key(|(index, quad)| (distance(quad), *index))?;
        u32::try_from(index).ok()
    }
}

/// 色を `depth` の生の画素にする。8 ビットは `palette` の最も近い色の番号。
///
/// # 契約
/// - 拒む: 8 ビットで色表が空なら `None` @test(colors_round_trip)
/// - 後: 8 ビットは最も近い色の番号、16 ビットは各色の上の 5 ビットの x555、24・32 ビットは 0x00RRGGBB @test(colors_round_trip)
#[must_use]
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(Rgb, Depth, &[Quad]) -> Option<u32>)]
pub fn to_raw(color: Rgb, depth: Depth, palette: &[Quad]) -> Option<u32> {
    let (red, green, blue) = (u32::from(color.red), u32::from(color.green), u32::from(color.blue));
    match depth {
        // 白黒だけの色表では、GDI は近い色へ寄せない。ちょうどある色だけをその番号にし、
        // 外れは 0 へ落とす (kikizake lines の random-105 と mono probe で実測)。
        Depth::Indexed1 => Some(u32::try_from(palette.iter().rposition(|quad| quad.rgb() == color).unwrap_or(0)).unwrap_or(0)),
        Depth::Indexed4 | Depth::Indexed8 => color.nearest(palette),
        Depth::Rgb555 | Depth::Rgb565 | Depth::Rgb24 | Depth::Rgb32 => Some(depth.masks()?.pack(red, green, blue)),
    }
}

/// 生の画素の色。8 ビットは色表を引く (表の外の番号なら `None`)。上の 8 ビット (32 ビット) と
/// 上の 1 ビット (16 ビット) は色に含めない。
///
/// # 契約
/// - 拒む: 8 ビットで色表の外の番号なら `None` @test(colors_round_trip)
/// - 後: 8 ビットは色表の色、16 ビットは 5 ビットを広げた色、24・32 ビットは下の 3 バイトの色。形式の幅の外のビットは見ない @test(depths_name_their_bits)
#[must_use]
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u32, Depth, &[Quad]) -> Option<Rgb>)]
pub fn from_raw(raw: u32, depth: Depth, palette: &[Quad]) -> Option<Rgb> {
    match depth {
        Depth::Indexed1 | Depth::Indexed4 | Depth::Indexed8 => palette.get(usize::try_from(raw & depth.mask()).ok()?).map(|quad| quad.rgb()),
        Depth::Rgb555 | Depth::Rgb565 | Depth::Rgb24 | Depth::Rgb32 => {
            let [red, green, blue] = depth.masks()?.unpack(raw, Widen::Repeat);
            Some(Rgb { red, green, blue })
        }
    }
}

/// 転送元をそのまま写す三項の ROP の番号。
pub(super) const SRCCOPY: u8 = 0xCC;

/// 三項の ROP の番号 (ROP の値の 16..24 ビット) を、ブラシ `p`・転送元 `s`・転送先 `d` の
/// ビットごとに適用する。番号の第 (p<<2 | s<<1 | d) ビットが結果のビット。
///
/// # 契約
/// - 後: ビットごとに、番号の第 (p<<2 | s<<1 | d) ビットを結果のビットにした値 @test(rop3_matches_the_named_operations)
#[must_use]
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u8, u32, u32, u32) -> u32)]
pub fn rop3(code: u8, p: u32, s: u32, d: u32) -> u32 {
    if code == SRCCOPY {
        return s;
    }
    let pick = |set: bool, value: u32| if set { value } else { !value };
    // 閉包で選ぶ繰り返し (`filter`) は Flux が扱えないので、`for` で集める。
    let mut result = 0;
    for index in 0u8..8 {
        if (code >> index) & 1 != 0 {
            result |= pick(index & 4 != 0, p) & pick(index & 2 != 0, s) & pick(index & 1 != 0, d);
        }
    }
    result
}

/// ROP の番号が転送元を使うか。
///
/// # 契約
/// - 後: 転送元のビットを替えると結果の変わる番号なら真 @test(rop3_matches_the_named_operations)
#[must_use]
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u8) -> bool)]
pub const fn uses_source(code: u8) -> bool {
    (code ^ (code >> 2)) & 0x33 != 0
}

/// ROP の番号がブラシを使うか。
///
/// # 契約
/// - 後: ブラシのビットを替えると結果の変わる番号なら真 @test(rop3_matches_the_named_operations)
#[must_use]
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u8) -> bool)]
pub const fn uses_pattern(code: u8) -> bool {
    (code ^ (code >> 4)) & 0x0F != 0
}



/// 装置の座標の矩形 (右と下は含まない)。
pub type Area = Rect<i64>;

/// 互いに重ならない空でない矩形の組 (更新の領域と描く範囲)。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Region(Vec<Area>);

impl Region {
    /// 一つの矩形の領域 (空なら空の領域)。
    ///
    /// # 契約
    /// - 後: 空なら空の領域、そうでなければその矩形だけの領域 @test(regions_hold_exactly_their_points)
    #[must_use]
    pub fn rect(area: Area) -> Region {
        Region(if area.is_empty() { Vec::new() } else { vec![area] })
    }

    /// 矩形 (互いに重ならない)。
    ///
    /// # 契約
    /// - 後: 互いに重ならない矩形の列 @test(regions_hold_exactly_their_points)
    #[must_use]
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    #[flux_rs::spec(fn(&Self) -> &[Area])]
    pub fn areas(&self) -> &[Area] {
        &self.0
    }

    /// 空か。
    ///
    /// # 契約
    /// - 後: 含む点が無ければ真 @test(regions_hold_exactly_their_points)
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// `area` を足す (既にある部分は足さない)。
    ///
    /// # 契約
    /// - 後: 前の点と `area` の点の和を、互いに重ならない矩形で持つ @test(regions_hold_exactly_their_points)
    /// - 変える: self
    pub fn add(&mut self, area: Area) {
        let mut pieces = Region::rect(area).0;
        for existing in &self.0 {
            pieces = pieces.into_iter().flat_map(|piece| piece.subtract(*existing)).collect();
        }
        self.0.extend(pieces);
    }

    /// `area` を除く。
    ///
    /// # 契約
    /// - 後: 前の点のうち `area` に含まれない点を、互いに重ならない矩形で持つ @test(regions_hold_exactly_their_points) @kani(gdi_region_remove)
    /// - 変える: self
    pub fn remove(&mut self, area: Area) {
        self.0 = self.0.iter().flat_map(|part| part.subtract(area)).collect();
    }

    /// `area` との重なり。
    ///
    /// # 契約
    /// - 後: 領域と `area` の両方に含まれる点の領域 @test(regions_hold_exactly_their_points)
    #[must_use]
    pub fn intersect(&self, area: Area) -> Region {
        Region(self.0.iter().map(|part| part.intersect(area)).filter(|part| !part.is_empty()).collect())
    }

    /// 二つの領域の重なり。
    ///
    /// # 契約
    /// - 後: 二つの領域の両方に含まれる点の領域 @test(regions_hold_exactly_their_points)
    #[must_use]
    pub fn intersect_region(&self, other: &Region) -> Region {
        Region(other.0.iter().flat_map(|area| self.intersect(*area).0).collect())
    }

    /// 囲む矩形。空なら `None`。
    ///
    /// # 契約
    /// - 拒む: 空の領域 (矩形が無い) なら `None` @test(regions_hold_exactly_their_points)
    /// - 後: 全ての矩形を囲む最も小さい矩形 @test(regions_hold_exactly_their_points)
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
    ///
    /// # 契約
    /// - 後: どれかの矩形が点を含めば真 @test(regions_hold_exactly_their_points)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&Self, i64, i64) -> bool)]
    pub fn contains(&self, x: i64, y: i64) -> bool {
        self.0.iter().any(|area| area.contains(x, y))
    }

    /// RectInRegion・RectVisible の照会は、幅や高さが 0 でも辺が内部に入れば真。
    /// 空の矩形を捨てる描画用の intersect とは区別する (kikizake query-12・clip-26)。
    ///
    /// # 契約
    /// - 前: 照会の対角は左上と右下にそろえてある
    /// - 後: どれかの矩形と縦横の両方で端が互いの反対側の端を越えていれば真
    #[must_use]
    pub(super) fn overlaps_rect(&self, rect: Area) -> bool {
        self.0.iter().any(|a| a.left < rect.right && rect.left < a.right && a.top < rect.bottom && rect.top < a.bottom)
    }

    /// 正規に並んだ矩形からそのまま作る (領域の演算の結果用)。
    ///
    /// # 契約
    /// - 前: `areas` は互いに重ならない
    /// - 後: その矩形の組の領域
    /// - 変える: なし
    /// - 失敗: 何も変えない
    #[must_use]
    pub(crate) fn of_sorted(areas: Vec<Area>) -> Region {
        Region(areas.into_iter().filter(|area| !area.is_empty()).collect())
    }

    /// ずらした領域。
    ///
    /// # 契約
    /// - 後: 全ての矩形を dx・dy だけずらした領域 @test(regions_hold_exactly_their_points)
    /// - 変える: なし
    /// - 失敗: 何も変えない @test(regions_hold_exactly_their_points)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&Self, i64, i64) -> Region)]
    pub fn offset(&self, dx: i64, dy: i64) -> Region {
        Region(self.0.iter().map(|area| Area {
            left: area.left.saturating_add(dx),
            top: area.top.saturating_add(dy),
            right: area.right.saturating_add(dx),
            bottom: area.bottom.saturating_add(dy),
        }).collect())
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
    /// 画素の無い並び (見えないか大きさが 0 のウィンドウ)。どの行の帯も無い。
    pub const EMPTY: Layout = Layout { width: 0, height: 0, top_down: true, depth: Depth::Rgb32, stride: 0 };

    /// BITMAPINFOHEADER の幅と高さ (負なら上から下) から。幅が正でない、高さが 0、大きすぎる
    /// なら `None`。
    ///
    /// # 契約
    /// - 拒む: 幅が正でない、高さが 0、全体のバイト数が 32 ビットに収まらなければ `None` @test(layouts_refuse_what_they_cannot_hold)
    /// - 後: 幅、高さの絶対値、負なら上から下、一行を 4 バイトの境へ揃えた行の幅の並び @test(bands_follow_the_row_order)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(i32, i32, Depth) -> Option<Layout>)]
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

    /// 描く先を借りる並び (DirectDraw の面の GetDC): 上から下で、行の幅は面のものをそのまま使う。
    ///
    /// # 契約
    /// - 拒む: 行の幅と高さの積が 32 ビットに収まらなければ `None`
    /// - 後: 上から下でその幅・高さ・形式・行の幅の並び @test(sake::guests dddc::the_default_host_matches_windows)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(u32, u32, Depth, u32) -> Option<Layout>)]
    pub fn borrowed(width: u32, height: u32, depth: Depth, stride: u32) -> Option<Layout> {
        stride.checked_mul(height)?;
        Some(Layout { width, height, top_down: true, depth, stride })
    }

    /// 幅 (画素)。
    ///
    /// # 契約
    /// - 後: 幅 (画素) @test(layouts_refuse_what_they_cannot_hold)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(Self) -> u32)]
    pub const fn width(self) -> u32 {
        self.width
    }

    /// 高さ (画素、正)。
    ///
    /// # 契約
    /// - 後: 高さ (画素、正) @test(layouts_refuse_what_they_cannot_hold)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(Self) -> u32)]
    pub const fn height(self) -> u32 {
        self.height
    }

    /// 画素の形式。
    ///
    /// # 契約
    /// - 後: 画素の形式 @test(layouts_refuse_what_they_cannot_hold)
    #[must_use]
    pub const fn depth(self) -> Depth {
        self.depth
    }

    /// 一行のバイト数 (4 バイトの境へ揃える)。
    ///
    /// # 契約
    /// - 後: 一行のバイト数 (4 の倍数で、画素のバイト数の和以上、それより 4 小さい数を超えない) @test(bands_follow_the_row_order)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(Self) -> u32)]
    pub const fn stride(self) -> u32 {
        self.stride
    }

    /// 上から下の行順なら真 (負の高さの DIB)。
    ///
    /// # 契約
    /// - 後: 上から下の行順なら真 @test(sake::guests gdipat::the_default_host_matches_windows)
    #[must_use]
    pub const fn top_down(self) -> bool {
        self.top_down
    }

    /// 全体のバイト数。
    ///
    /// # 契約
    /// - 後: 行の幅と高さの積 (作るときに収まると確かめてある) @test(layouts_refuse_what_they_cannot_hold)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(Self) -> u32)]
    pub const fn bytes(self) -> u32 {
        self.stride.wrapping_mul(self.height)
    }

    /// 画面全体の矩形。
    ///
    /// # 契約
    /// - 後: 左上が原点で、幅と高さの矩形 @test(layouts_refuse_what_they_cannot_hold)
    #[must_use]
    pub fn bounds(self) -> Area {
        Area::at(0, 0, i64::from(self.width), i64::from(self.height))
    }

    /// 画面の行 `top..bottom` (上から数える) を含むメモリの帯: (先頭からの位置, バイト数)。
    ///
    /// # 契約
    /// - 拒む: 空の範囲か、下が高さを超えれば `None` @test(bands_follow_the_row_order)
    /// - 後: 行の全体を含む帯 (上から下なら上の行から、下から上なら下の行から並ぶ) @test(bands_follow_the_row_order)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(Self, u32, u32) -> Option<Band>)]
    pub fn band(self, top: u32, bottom: u32) -> Option<Band> {
        if top >= bottom || bottom > self.height {
            return None;
        }
        let first = if self.top_down { top } else { self.height.checked_sub(bottom)? };
        let rows = bottom.checked_sub(top)?;
        Some(Band { layout: self, rect: Rect { left: 0, top, right: self.width, bottom }, offset: first.checked_mul(self.stride)?, len: rows.checked_mul(self.stride)? })
    }

    /// 画面の行 `y` の列 `left..right` だけのメモリの帯 (行の他の画素は含まない)。
    ///
    /// # 契約
    /// - 拒む: 空の列の範囲、右が幅を超える、行が面の外なら `None` @test(a_span_holds_only_its_columns)
    /// - 後: 行 `y` の列 `left..right` だけの帯 @test(a_span_holds_only_its_columns)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(Self, u32, u32, u32) -> Option<Band>)]
    pub fn span(self, y: u32, left: u32, right: u32) -> Option<Band> {
        if left >= right || right > self.width {
            return None;
        }
        let row = self.band(y, y.checked_add(1)?)?;
        if self.depth.packed() {
            // バイトの境に揃わない画素: 帯は左端をバイトの境の画素へ丸め、バイト列は列の
            // 範囲を含む全体。右端もバイトの境へ切り上げる (読み書きは画素ごとに正確)。
            let per_byte = 8u32.checked_div(u32::from(self.depth.bits()))?;
            let left = left.checked_div(per_byte)?.checked_mul(per_byte)?;
            let right = right.checked_add(per_byte.checked_sub(1)?)?.checked_div(per_byte)?.checked_mul(per_byte)?.min(self.width);
            let first = left.checked_mul(u32::from(self.depth.bits()))? / 8;
            let last = right.checked_mul(u32::from(self.depth.bits()))?.checked_add(7)? / 8;
            let offset = row.offset.checked_add(first)?;
            return Some(Band { rect: Rect { left, right, ..row.rect }, offset, len: last.checked_sub(first)?, ..row });
        }
        let size = u32::try_from(self.depth.bytes()).ok()?;
        let offset = row.offset.checked_add(left.checked_mul(size)?)?;
        Some(Band { rect: Rect { left, right, ..row.rect }, offset, len: right.checked_sub(left)?.checked_mul(size)?, ..row })
    }
}

/// メモリの連続した行の帯。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Band {
    layout: Layout,
    /// 帯が含む画面の行 `top..bottom` と列 `left..right` (行の全体か、一行の一部)。
    rect: Rect<u32>,
    /// DIB の先頭から帯の先頭までのバイト数。
    pub offset: u32,
    /// 帯のバイト数。
    pub len: u32,
}

impl Band {
    /// 帯の中の画素 (x, y) の位置 (y は画面の行)。帯の外なら `None`。
    ///
    /// # 契約
    /// - 拒む: 帯の外の画素なら `None`
    /// - 後: 帯の先頭からの画素の位置 (行の並びの順に従う)
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(Self, u32, u32) -> Option<usize>)]
    fn at(self, x: u32, y: u32) -> Option<usize> {
        if !self.rect.contains(x, y) {
            return None;
        }
        let row = if self.layout.top_down { y.checked_sub(self.rect.top)? } else { self.rect.bottom.checked_sub(1)?.checked_sub(y)? };
        let column = x.checked_sub(self.rect.left)?;
        if self.layout.depth.packed() {
            // バイトの境に揃わない画素: 帯の左端はバイトの境に揃えてある (span が丸める) ので、
            // 画素のビットは帯の先頭から column・bits ビットの位置。画素はバイトをまたがない。
            let bits = u32::from(self.layout.depth.bits());
            let bit = row.checked_mul(self.layout.stride.checked_mul(8)?)?.checked_add(column.checked_mul(bits)?)?;
            usize::try_from(bit.checked_add(7)? / 8).ok()
        } else {
            let at = row.checked_mul(self.layout.stride)?.checked_add(column.checked_mul(u32::try_from(self.layout.depth.bytes()).ok()?)?)?;
            usize::try_from(at).ok()
        }
    }

    /// 帯の先頭からの画素のビットの位置 (バイトの境に揃わない形式用。画素はバイトをまたがない)。
    ///
    /// # 契約
    /// - 拒む: 帯の外の画素なら `None`
    /// - 後: 帯の先頭のバイトの最上位ビットを 0 とする、画素の最上位ビットの位置
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(Self, u32, u32) -> Option<u32>)]
    fn bit_at(self, x: u32, y: u32) -> Option<u32> {
        if !self.rect.contains(x, y) {
            return None;
        }
        let column = x.checked_sub(self.rect.left)?;
        let row = if self.layout.top_down { y.checked_sub(self.rect.top)? } else { self.rect.bottom.checked_sub(1)?.checked_sub(y)? };
        let bits = u32::from(self.layout.depth.bits());
        row.checked_mul(self.layout.stride.checked_mul(8)?)?.checked_add(column.checked_mul(bits)?)
    }

    /// 帯 `bytes` から画素 (x, y) の生の値を読む。
    ///
    /// # 契約
    /// - 拒む: 帯の外の画素か、バイト列が足りなければ `None` @test(bands_follow_the_row_order)
    /// - 後: 画素の生の値 (形式の幅だけ) @test(bands_follow_the_row_order)
    #[must_use]
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
    #[flux_rs::spec(fn(Self, &[u8], u32, u32) -> Option<u32>)]
    pub fn get(self, bytes: &[u8], x: u32, y: u32) -> Option<u32> {
        if self.layout.depth.packed() {
            let bit = self.bit_at(x, y)?;
            let byte = usize::try_from(bit / 8).ok()?;
            let bits = u32::from(self.layout.depth.bits());
            let shift = 8u32.checked_sub(bit % 8)?.checked_sub(bits)?;
            let mask = self.layout.depth.mask();
            return Some((u32::from(*bytes.get(byte)?) >> shift) & mask);
        }
        pixels::read_le(bytes, self.at(x, y)?, self.layout.depth.bytes())
    }

    /// 帯 `bytes` の画素 (x, y) へ生の値を書く (形式の幅の外のビットは捨てる)。
    ///
    /// # 契約
    /// - 拒む: 帯の外の画素か、バイト列が足りなければ `None` (何も書かない) @test(bands_follow_the_row_order)
    /// - 後: 画素のバイトだけに、形式の幅の外を捨てた値を書く @test(bands_follow_the_row_order)
    /// - 変える: bytes
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(Self, &mut [u8], u32, u32, u32) -> Option<()>)]
    pub fn put(self, bytes: &mut [u8], x: u32, y: u32, raw: u32) -> Option<()> {
        let depth = self.layout.depth;
        if depth.packed() {
            let bit = self.bit_at(x, y)?;
            let byte = usize::try_from(bit / 8).ok()?;
            let bits = u32::from(depth.bits());
            let shift = 8u32.checked_sub(bit % 8)?.checked_sub(bits)?;
            let mask = depth.mask();
            let value = u8::try_from((raw & mask) << shift).ok()?;
            let clearing = u8::try_from(mask << shift).ok()?;
            let cell = bytes.get_mut(byte)?;
            *cell = (*cell & !clearing) | value;
            return Some(());
        }
        pixels::write_le(bytes, self.at(x, y)?, depth.bytes(), raw)
    }

    /// 帯の行 `y` の列 `columns` のバイトの範囲。
    ///
    /// # 契約
    /// - 前: バイトの境に揃った形式 (packed でない) @caller
    /// - 拒む: 空の範囲か、帯の外の列か行なら `None`
    /// - 後: 列の全ての画素のバイトだけの、帯の先頭からの範囲
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (届かなければ None)
    #[flux_rs::spec(fn(Self, u32, Range<u32>) -> Option<Range<usize>>)]
    fn row_bytes(self, y: u32, columns: Range<u32>) -> Option<Range<usize>> {
        let last = self.at(columns.end.checked_sub(1)?, y)?;
        let first = self.at(columns.start, y)?;
        let end = last.checked_add(self.layout.depth.bytes())?;
        (first < end).then_some(first..end)
    }

    /// 帯 `bytes` の行 `y` の列 `columns` の生の値を、左から `out` に入れる (前の中身は捨てる)。画素ごとの
    /// [`Band::get`] と同じ値を、行の位置を一度だけ計算して読む。
    ///
    /// # 契約
    /// - 拒む: 空の範囲、帯の外の画素、バイト列が足りなければ `None` @test(rows_are_their_pixels)
    /// - 後: `out` は列ごとの `get` の値の並び @test(rows_are_their_pixels)
    /// - 変える: out
    /// - 失敗: 変えうる out — 前の中身は捨て、読めた画素まで入る @test(rows_are_their_pixels)
    #[must_use]
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
    #[flux_rs::spec(fn(Self, &[u8], u32, Range<u32>, &mut Vec<u32>) -> Option<()>)]
    pub fn read_row(self, bytes: &[u8], y: u32, columns: Range<u32>, out: &mut Vec<u32>) -> Option<()> {
        out.clear();
        if self.layout.depth.packed() {
            if columns.is_empty() {
                return None;
            }
            for x in columns {
                out.push(self.get(bytes, x, y)?);
            }
            return Some(());
        }
        let row = bytes.get(self.row_bytes(y, columns)?)?;
        match self.layout.depth {
            Depth::Indexed1 | Depth::Indexed4 | Depth::Indexed8 => out.extend(row.iter().map(|value| u32::from(*value))),
            Depth::Rgb555 | Depth::Rgb565 => out.extend(row.as_chunks::<2>().0.iter().map(|pair| u32::from(u16::from_le_bytes(*pair)))),
            Depth::Rgb24 => out.extend(row.as_chunks::<3>().0.iter().map(|&[blue, green, red]| u32::from_le_bytes([blue, green, red, 0]))),
            Depth::Rgb32 => out.extend(row.as_chunks::<4>().0.iter().map(|quad| u32::from_le_bytes(*quad))),
        }
        Some(())
    }

    /// 帯 `bytes` の行 `y` の列 `left` から右へ `raws` を順に書く。画素ごとの [`Band::put`] と同じ値を、行の位置を
    /// 一度だけ計算して書く。
    ///
    /// # 契約
    /// - 拒む: `raws` が空、帯の外の画素、バイト列が足りなければ `None` @test(rows_are_their_pixels)
    /// - 後: 列ごとに `put` したのと同じバイト @test(rows_are_their_pixels)
    /// - 変える: bytes
    /// - 失敗: 変えうる bytes — バイトの境に揃わない形式は書けた画素まで書く。他の形式は何も書かない @test(rows_are_their_pixels)
    #[must_use]
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
    #[flux_rs::spec(fn(Self, &mut [u8], u32, u32, &[u32]) -> Option<()>)]
    pub fn write_row(self, bytes: &mut [u8], y: u32, left: u32, raws: &[u32]) -> Option<()> {
        let columns = left..left.checked_add(u32::try_from(raws.len()).ok()?)?;
        if self.layout.depth.packed() {
            if columns.is_empty() {
                return None;
            }
            for (x, raw) in columns.zip(raws) {
                self.put(bytes, x, y, *raw)?;
            }
            return Some(());
        }
        let row = bytes.get_mut(self.row_bytes(y, columns)?)?;
        match self.layout.depth {
            Depth::Indexed1 | Depth::Indexed4 | Depth::Indexed8 => {
                for (slot, raw) in row.iter_mut().zip(raws) {
                    let [value, ..] = raw.to_le_bytes();
                    *slot = value;
                }
            }
            Depth::Rgb555 | Depth::Rgb565 => {
                for (slot, raw) in row.as_chunks_mut::<2>().0.iter_mut().zip(raws) {
                    let [low, high, ..] = raw.to_le_bytes();
                    *slot = [low, high];
                }
            }
            Depth::Rgb24 => {
                for (slot, raw) in row.as_chunks_mut::<3>().0.iter_mut().zip(raws) {
                    let [blue, green, red, _] = raw.to_le_bytes();
                    *slot = [blue, green, red];
                }
            }
            Depth::Rgb32 => {
                for (slot, raw) in row.as_chunks_mut::<4>().0.iter_mut().zip(raws) {
                    *slot = raw.to_le_bytes();
                }
            }
        }
        Some(())
    }
}
