//! DIB の画素の規則: 行の並びと幅、生の画素と色 (COLORREF) の変換、三項の ROP。
//!
//! ここはゲストのメモリに触れない。呼び出し側が DIB のメモリから行の帯を読み、ここで画素を
//! 書き換え、書き戻す。規則は Windows 実機の出力 (guest/gdi.golden) で確かめる。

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
    /// - 前: なし
    /// - 拒む: 1・4・8・16・24・32 以外なら `None` @test(depths_name_their_bits)
    /// - 後: そのビット数の形式 @test(depths_name_their_bits)
    #[must_use]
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
    /// - 前: なし
    /// - 後: 1・4・8・16・24・32 (`from_bits` の逆) @test(depths_name_their_bits)
    #[must_use]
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
    /// - 前: なし
    /// - 後: ビット数の 8 分の 1 @test(depths_name_their_bits)
    #[must_use]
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
    /// - 前: なし
    /// - 後: 一画素のビット数が 8 を割り切らない (8 未満の) 形式なら真 @test(depths_name_their_bits)
    #[must_use]
    pub const fn packed(self) -> bool {
        matches!(self, Depth::Indexed1 | Depth::Indexed4)
    }

    /// 生の画素の値のうち、メモリに書くビット。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 一画素のバイト数の幅の、全てのビットが立った値
    pub(crate) const fn mask(self) -> u32 {
        match self {
            Depth::Indexed1 => 0x1,
            Depth::Indexed4 => 0xF,
            Depth::Indexed8 => 0xFF,
            Depth::Rgb555 | Depth::Rgb565 => 0xFFFF,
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
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 青・緑・赤・予約の順の 4 バイトの色 @test(depths_name_their_bits)
    #[must_use]
    pub const fn from_bytes([blue, green, red, reserved]: [u8; 4]) -> Quad {
        Quad { blue, green, red, reserved }
    }

    /// メモリの 4 バイト。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 青・緑・赤・予約の順の 4 バイト (`from_bytes` の逆) @test(depths_name_their_bits)
    #[must_use]
    pub const fn bytes(self) -> [u8; 4] {
        [self.blue, self.green, self.red, self.reserved]
    }

    /// # 契約
    /// - 前: なし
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
    /// - 前: なし
    /// - 拒む: 上の 8 ビットが 0 でなければ `None` @test(depths_name_their_bits)
    /// - 後: 下から赤・緑・青のバイトの色 @test(colors_round_trip)
    #[must_use]
    pub fn from_colorref(value: u32) -> Option<Rgb> {
        let [red, green, blue, flags] = value.to_le_bytes();
        (flags == 0).then_some(Rgb { red, green, blue })
    }

    /// 生の COLORREF を色に解釈する — 上位のバイトが 0 (COLORREF) か 2 (PALETTERGB) なら赤・緑・青そのまま、
    /// 他なら PALETTEINDEX として標準のパレットの項目 (外は黒)。
    /// (membad プローブの pal.cidx5/cidxbig/crgb と bkfill.hi3idx4/hi3rgb — 32 ビットの装置で測った規則。
    /// 上位のバイトが 3 以上でもエラーにはならず色表を引く — 0x03000004 は項目 4 の色になる)
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: なし
    /// - 後: 解釈した色。PALETTEINDEX の番号は下位の語だけで上位の語は無視する @test(sake::devbitmap devbitmap::the_default_host_matches_windows)
    /// - 失敗: 何も変えない @test(sake::devbitmap devbitmap::the_default_host_matches_windows)
    pub fn resolve_colorref(value: u32) -> Rgb {
        let [red, green, blue, flags] = value.to_le_bytes();
        match flags {
            0 | 2 => Rgb { red, green, blue },
            _ => {
                let Some(entry) = super::palette::DEFAULT_ENTRIES.get(usize::from(u16::from_le_bytes([red, green]))) else {
                    return Rgb { red: 0, green: 0, blue: 0 };
                };
                let [red, green, blue, _] = entry.to_le_bytes();
                Rgb { red, green, blue }
            }
        }
    }

    /// COLORREF (0x00BBGGRR)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 0x00BBGGRR (`from_colorref` の逆) @test(colors_round_trip)
    #[must_use]
    pub fn colorref(self) -> u32 {
        u32::from_le_bytes([self.red, self.green, self.blue, 0])
    }

    /// 色表 `palette` の中で最も近い色の番号。距離は赤・緑・青の差の二乗の和、同じ距離なら
    /// 小さい番号。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 色表が空なら `None` @test(the_nearest_color_is_nearest)
    /// - 後: 赤・緑・青の差の二乗の和が最も小さく、同じなら最も小さい番号 @test(the_nearest_color_is_nearest)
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
///
/// # 契約
/// - 前: なし
/// - 後: 下の 5 ビットを上へ寄せ、その上の 3 ビットを下へ繰り返した 8 ビット
const fn widen5(value: u32) -> u8 {
    let value = value & 0x1F;
    let [low, ..] = ((value << 3) | (value >> 2)).to_le_bytes();
    low
}

/// 6 ビットの値を 8 ビットへ広げる (上の 2 ビットを下へ繰り返す)。
///
/// # 契約
/// - 前: なし
/// - 後: 下の 6 ビットを上へ寄せ、その上の 2 ビットを下へ繰り返した 8 ビット
const fn widen6(value: u32) -> u8 {
    let value = value & 0x3F;
    let [low, ..] = ((value << 2) | (value >> 4)).to_le_bytes();
    low
}

/// 色を `depth` の生の画素にする。8 ビットは `palette` の最も近い色の番号。
///
/// # 契約
/// - 前: なし
/// - 拒む: 8 ビットで色表が空なら `None` @test(colors_round_trip)
/// - 後: 8 ビットは最も近い色の番号、16 ビットは各色の上の 5 ビットの x555、24・32 ビットは 0x00RRGGBB @test(colors_round_trip)
#[must_use]
pub fn to_raw(color: Rgb, depth: Depth, palette: &[Quad]) -> Option<u32> {
    let (red, green, blue) = (u32::from(color.red), u32::from(color.green), u32::from(color.blue));
    match depth {
        // 白黒だけの色表では、GDI は近い色へ寄せない。ちょうどある色だけをその番号にし、
        // 外れは 0 へ落とす (kikizake lines の random-105 と mono probe で実測)。
        Depth::Indexed1 => Some(crate::guest::len32_saturating(palette.iter().rposition(|quad| quad.rgb() == color).unwrap_or(0))),
        Depth::Indexed4 | Depth::Indexed8 => color.nearest(palette),
        Depth::Rgb555 => Some(((red >> 3) << 10) | ((green >> 3) << 5) | (blue >> 3)),
        Depth::Rgb565 => Some(((red >> 3) << 11) | ((green >> 2) << 5) | (blue >> 3)),
        Depth::Rgb24 | Depth::Rgb32 => Some((red << 16) | (green << 8) | blue),
    }
}

/// 色を SetPixel の規則で `depth` の生の画素にする。1 ビットだけが `to_raw` と違い、
/// ペンの純白だけの規則ではなく色表への距離で白か黒かを選ぶ
/// (guest/gdi1sp — 0x808080 は白・0x606060 は黒。ペンはどちらも黒)。
///
/// # 契約
/// - 前: なし
/// - 拒む: 8 ビット以下で色表が空なら `None`
/// - 後: 1・4・8 ビットは最も近い色の番号、他は `to_raw` と同じ @test(sake::gdi gdi::the_gdi_scenario_matches_windows)
#[must_use]
pub fn to_raw_nearest(color: Rgb, depth: Depth, palette: &[Quad]) -> Option<u32> {
    match depth {
        Depth::Indexed1 => color.nearest(palette),
        Depth::Indexed4 | Depth::Indexed8 | Depth::Rgb555 | Depth::Rgb565 | Depth::Rgb24 | Depth::Rgb32 => to_raw(color, depth, palette),
    }
}

/// 生の画素の色。8 ビットは色表を引く — 表の外の番号は黒 (membad プローブの pxout.two/three —
/// clrused の外のメモリに色が仕込んでも読まず黒になる)。上の 8 ビット (32 ビット) と
/// 上の 1 ビット (16 ビット) は色に含めない。
///
/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: 8 ビットは色表の色 (外は黒)、16 ビットは 5 ビットを広げた色、24・32 ビットは下の 3 バイトの色。形式の幅の外のビットは見ない @test(depths_name_their_bits)
#[must_use]
pub fn from_raw(raw: u32, depth: Depth, palette: &[Quad]) -> Rgb {
    let [blue, green, red, _] = raw.to_le_bytes();
    match depth {
        Depth::Indexed1 | Depth::Indexed4 | Depth::Indexed8 => {
            let black = Rgb { red: 0, green: 0, blue: 0 };
            usize::try_from(raw & depth.mask()).ok().and_then(|index| palette.get(index)).map_or(black, |quad| quad.rgb())
        }
        Depth::Rgb555 => Rgb { red: widen5(raw >> 10), green: widen5(raw >> 5), blue: widen5(raw) },
        Depth::Rgb565 => Rgb { red: widen5(raw >> 11), green: widen6(raw >> 5), blue: widen5(raw) },
        Depth::Rgb24 | Depth::Rgb32 => Rgb { red, green, blue },
    }
}

/// 転送元をそのまま写す三項の ROP の番号。
pub(super) const SRCCOPY: u8 = 0xCC;

/// 三項の ROP の番号 (ROP の値の 16..24 ビット) を、ブラシ `p`・転送元 `s`・転送先 `d` の
/// ビットごとに適用する。番号の第 (p<<2 | s<<1 | d) ビットが結果のビット。
///
/// # 契約
/// - 前: なし
/// - 後: ビットごとに、番号の第 (p<<2 | s<<1 | d) ビットを結果のビットにした値 @test(rop3_matches_the_named_operations)
#[must_use]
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
/// - 前: なし
/// - 後: 転送元のビットを替えると結果の変わる番号なら真 @test(rop3_matches_the_named_operations)
#[must_use]
pub const fn uses_source(code: u8) -> bool {
    (code ^ (code >> 2)) & 0x33 != 0
}

/// ROP の番号がブラシを使うか。
///
/// # 契約
/// - 前: なし
/// - 後: ブラシのビットを替えると結果の変わる番号なら真 @test(rop3_matches_the_named_operations)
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
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 左上が (x, y)、右下が大きさを (上限で止めて) 足した点の矩形 @test(layouts_refuse_what_they_cannot_hold)
    #[must_use]
    pub const fn at(x: i64, y: i64, width: i64, height: i64) -> Area {
        Area { left: x, top: y, right: x.saturating_add(width), bottom: y.saturating_add(height) }
    }

    /// 重なり。重ならなければ空の矩形。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 両方に含まれる点だけを含む矩形 (重ならなければ空) @test(intersection_is_the_common_points)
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
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 含む点が無ければ真 @test(intersection_is_the_common_points)
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.left >= self.right || self.top >= self.bottom
    }

    /// 点を含むか。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 左と上を含み、右と下を含まない範囲に点があれば真 @test(intersection_is_the_common_points)
    #[must_use]
    pub const fn contains(self, x: i64, y: i64) -> bool {
        self.left <= x && x < self.right && self.top <= y && y < self.bottom
    }

    /// 平行に動かす。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 各点を (dx, dy) だけ動かした矩形 @test(regions_hold_exactly_their_points)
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
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: `cut` に含まれない点をちょうど一度ずつ含む、空でない 4 つまでの矩形 @test(regions_hold_exactly_their_points)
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
///
/// 二つ目のフィールドは囲む矩形の上書き — 多角形の走査では底が頂点の ymax まで
/// 伸びる (rgprobe25)。COPY と OffsetRgn はこの上書きを保ち、他の組み合わせは落とす。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Region(Vec<Area>, Option<Area>);

impl Region {
    /// 一つの矩形の領域 (空なら空の領域)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 空なら空の領域、そうでなければその矩形だけの領域 @test(regions_hold_exactly_their_points)
    #[must_use]
    pub fn rect(area: Area) -> Region {
        Region(if area.is_empty() { Vec::new() } else { vec![area] }, None)
    }

    /// 矩形 (互いに重ならない)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 互いに重ならない矩形の列 @test(regions_hold_exactly_their_points)
    #[must_use]
    pub fn areas(&self) -> &[Area] {
        &self.0
    }

    /// 空か。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 含む点が無ければ真 @test(regions_hold_exactly_their_points)
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// `area` を足す (既にある部分は足さない)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 前の点と `area` の点の和を、互いに重ならない矩形で持つ @test(regions_hold_exactly_their_points)
    /// - 変える: self
    pub fn add(&mut self, area: Area) {
        let mut pieces = Region::rect(area).0;
        for existing in &self.0 {
            pieces = pieces.into_iter().flat_map(|piece| piece.subtract(*existing)).collect();
        }
        self.0.extend(pieces);
        self.1 = None;
    }

    /// `area` との重なり。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 領域と `area` の両方に含まれる点の領域 @test(regions_hold_exactly_their_points)
    #[must_use]
    pub fn intersect(&self, area: Area) -> Region {
        Region(self.0.iter().map(|part| part.intersect(area)).filter(|part| !part.is_empty()).collect(), None)
    }

    /// 二つの領域の重なり。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 二つの領域の両方に含まれる点の領域 @test(regions_hold_exactly_their_points)
    #[must_use]
    pub fn intersect_region(&self, other: &Region) -> Region {
        Region(other.0.iter().flat_map(|area| self.intersect(*area).0).collect(), None)
    }

    /// 囲む矩形。空なら `None`。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 空の領域 (矩形が無い) なら `None` @test(regions_hold_exactly_their_points)
    /// - 後: 全ての矩形を囲む最も小さい矩形 @test(regions_hold_exactly_their_points)
    #[must_use]
    pub fn bounds(&self) -> Option<Area> {
        self.1.or_else(|| self.tight_bounds())
    }

    /// 点を含むか。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: どれかの矩形が点を含めば真 @test(regions_hold_exactly_their_points)
    #[must_use]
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
        Region(areas.into_iter().filter(|area| !area.is_empty()).collect(), None)
    }

    /// ずらした領域。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 全ての矩形を dx・dy だけずらした領域 @test(regions_hold_exactly_their_points)
    /// - 変える: なし
    /// - 失敗: 何も変えない @test(regions_hold_exactly_their_points)
    #[must_use]
    pub fn offset(&self, dx: i64, dy: i64) -> Region {
        let shift = |area: &Area| Area {
            left: area.left.saturating_add(dx),
            top: area.top.saturating_add(dy),
            right: area.right.saturating_add(dx),
            bottom: area.bottom.saturating_add(dy),
        };
        Region(self.0.iter().map(shift).collect(), self.1.map(|area| shift(&area)))
    }

    /// 底の辺を `ymax` まで伸ばした囲む矩形の上書きを足す (多角形の走査の規則)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 囲む矩形の底が `ymax` かタイトな底の大きい方になった領域
    /// - 変える: なし
    /// - 失敗: 何も変えない
    #[must_use]
    pub(crate) fn with_extended_bottom(self, ymax: i64) -> Region {
        let Some(tight) = self.tight_bounds() else { return self };
        if ymax <= tight.bottom {
            return self;
        }
        Region(self.0, Some(Area { bottom: ymax, ..tight }))
    }

    /// 矩形だけから測ったタイトな囲む矩形 (上書きを無視する)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 空の領域なら `None`
    /// - 後: 全ての矩形を囲む最も小さい矩形 (囲む矩形の上書きは見ない)
    /// - 変える: なし
    /// - 失敗: 何も変えない
    fn tight_bounds(&self) -> Option<Area> {
        let first = *self.0.first()?;
        Some(self.0.iter().fold(first, |all, area| Area {
            left: all.left.min(area.left),
            top: all.top.min(area.top),
            right: all.right.max(area.right),
            bottom: all.bottom.max(area.bottom),
        }))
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
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 幅が正でない、高さが 0、全体のバイト数が 32 ビットに収まらなければ `None` @test(layouts_refuse_what_they_cannot_hold)
    /// - 後: 幅、高さの絶対値、負なら上から下、一行を 4 バイトの境へ揃えた行の幅の並び @test(bands_follow_the_row_order)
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

    /// 描く先を借りる並び (DirectDraw の面の GetDC): 上から下で、行の幅は面のものをそのまま使う。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 行の幅と高さの積が 32 ビットに収まらなければ `None`
    /// - 後: 上から下でその幅・高さ・形式・行の幅の並び @test(sake::dddc dddc::the_dddc_scenario_matches_windows)
    #[must_use]
    pub fn borrowed(width: u32, height: u32, depth: Depth, stride: u32) -> Option<Layout> {
        stride.checked_mul(height)?;
        Some(Layout { width, height, top_down: true, depth, stride })
    }

    /// 幅 (画素)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 幅 (画素) @test(layouts_refuse_what_they_cannot_hold)
    #[must_use]
    pub const fn width(self) -> u32 {
        self.width
    }

    /// 高さ (画素、正)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 高さ (画素、正) @test(layouts_refuse_what_they_cannot_hold)
    #[must_use]
    pub const fn height(self) -> u32 {
        self.height
    }

    /// 画素の形式。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 画素の形式 @test(layouts_refuse_what_they_cannot_hold)
    #[must_use]
    pub const fn depth(self) -> Depth {
        self.depth
    }

    /// 一行のバイト数 (4 バイトの境へ揃える)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 一行のバイト数 (4 の倍数で、画素のバイト数の和以上、それより 4 小さい数を超えない) @test(bands_follow_the_row_order)
    #[must_use]
    pub const fn stride(self) -> u32 {
        self.stride
    }

    /// 上から下の行順なら真 (負の高さの DIB)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 上から下の行順なら真 @test(sake::gdipat gdipat::the_gdipat_scenario_matches_windows)
    #[must_use]
    pub const fn top_down(self) -> bool {
        self.top_down
    }

    /// 全体のバイト数。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 行の幅と高さの積 (作るときに収まると確かめてある) @test(layouts_refuse_what_they_cannot_hold)
    #[must_use]
    pub const fn bytes(self) -> u32 {
        self.stride.wrapping_mul(self.height)
    }

    /// 画面全体の矩形。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 左上が原点で、幅と高さの矩形 @test(layouts_refuse_what_they_cannot_hold)
    #[must_use]
    pub fn bounds(self) -> Area {
        Area::at(0, 0, i64::from(self.width), i64::from(self.height))
    }

    /// 画面の行 `top..bottom` (上から数える) を含むメモリの帯: (先頭からの位置, バイト数)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 空の範囲か、下が高さを超えれば `None` @test(bands_follow_the_row_order)
    /// - 後: 行の全体を含む帯 (上から下なら上の行から、下から上なら下の行から並ぶ) @test(bands_follow_the_row_order)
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
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 空の列の範囲、右が幅を超える、行が面の外なら `None` @test(a_span_holds_only_its_columns)
    /// - 後: 行 `y` の列 `left..right` だけの帯 @test(a_span_holds_only_its_columns)
    #[must_use]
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
            return Some(Band { left, right, offset, len: last.checked_sub(first)?, ..row });
        }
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
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 帯の外の画素なら `None`
    /// - 後: 帯の先頭からの画素の位置 (行の並びの順に従う)
    fn at(self, x: u32, y: u32) -> Option<usize> {
        if x < self.left || x >= self.right || y < self.top || y >= self.bottom {
            return None;
        }
        let row = if self.layout.top_down { y.checked_sub(self.top)? } else { self.bottom.checked_sub(1)?.checked_sub(y)? };
        let column = x.checked_sub(self.left)?;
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
    /// - 前: なし
    /// - 拒む: 帯の外の画素なら `None`
    /// - 後: 帯の先頭のバイトの最上位ビットを 0 とする、画素の最上位ビットの位置
    fn bit_at(self, x: u32, y: u32) -> Option<u32> {
        if x < self.left || x >= self.right || y < self.top || y >= self.bottom {
            return None;
        }
        let column = x.checked_sub(self.left)?;
        let row = if self.layout.top_down { y.checked_sub(self.top)? } else { self.bottom.checked_sub(1)?.checked_sub(y)? };
        let bits = u32::from(self.layout.depth.bits());
        row.checked_mul(self.layout.stride.checked_mul(8)?)?.checked_add(column.checked_mul(bits)?)
    }

    /// 帯 `bytes` から画素 (x, y) の生の値を読む。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 帯の外の画素か、バイト列が足りなければ `None` @test(bands_follow_the_row_order)
    /// - 後: 画素の生の値 (形式の幅だけ) @test(bands_follow_the_row_order)
    #[must_use]
    pub fn get(self, bytes: &[u8], x: u32, y: u32) -> Option<u32> {
        if self.layout.depth.packed() {
            let bit = self.bit_at(x, y)?;
            let byte = usize::try_from(bit / 8).ok()?;
            let bits = u32::from(self.layout.depth.bits());
            let shift = 8u32.checked_sub(bit % 8)?.checked_sub(bits)?;
            let mask = self.layout.depth.mask();
            return Some((u32::from(*bytes.get(byte)?) >> shift) & mask);
        }
        let at = self.at(x, y)?;
        let part = bytes.get(at..at.checked_add(self.layout.depth.bytes())?)?;
        let mut word = [0u8; 4];
        word.get_mut(..part.len())?.copy_from_slice(part);
        Some(u32::from_le_bytes(word))
    }

    /// 帯 `bytes` の画素 (x, y) へ生の値を書く (形式の幅の外のビットは捨てる)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 帯の外の画素か、バイト列が足りなければ `None` (何も書かない) @test(bands_follow_the_row_order)
    /// - 後: 画素のバイトだけに、形式の幅の外を捨てた値を書く @test(bands_follow_the_row_order)
    /// - 変える: bytes
    #[must_use]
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
        let at = self.at(x, y)?;
        let word = (raw & depth.mask()).to_le_bytes();
        bytes.get_mut(at..at.checked_add(depth.bytes())?)?.copy_from_slice(word.get(..depth.bytes())?);
        Some(())
    }
}
