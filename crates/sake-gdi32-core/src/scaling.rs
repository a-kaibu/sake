//! em の単位の値を画素にする計算と、機械のフォントの行と幅の足し方。

use sake_font::cleartype::{Over, emboldening, nearest};

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// em の画素の数 `ppem` と、em の単位の数 `upm`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Em {
    /// em の画素の数。
    pub ppem: u32,
    /// unitsPerEm。
    pub upm: u16,
}

impl Em {
/// em の単位の値 `units` を em の画素の数 `ppem` の大きさの画素にする (半分は切り上げ)。
///
/// Windows 実機 (guest/sysfont.golden): 送り幅・tmAscent・tmAveCharWidth・tmMaxCharWidth は全て
/// (値 × ppem + unitsPerEm / 2) / unitsPerEm の切り捨て。
///
/// # 契約
/// - 拒む: unitsPerEm が 0 か、32 ビットに収まらなければ `None`
/// - 後: (`units` × `ppem` + `upm` / 2) / `upm` @kani(gdi_system_scaled) @test(sake::guests sysfont::the_default_host_matches_windows)
#[must_use]
    pub fn unsigned(self, units: u32) -> Option<i32> {
        let upm = u32::from(self.upm);
        let value = units.checked_mul(self.ppem)?.checked_add(upm.checked_div(2)?)?.checked_div(upm)?;
        i32::try_from(value).ok()
    }

/// em の単位の符号付きの値 `units` を em の画素の数 `ppem` の大きさの画素にする (半分は 0 から遠い方へ)。
///
/// # 契約
/// - 拒む: `upm` が 0 か、32 ビットに収まらなければ `None`
/// - 後: `units` × `ppem` / `upm` に最も近い整数 (半分は 0 から遠い方) @kani(gdi_outline_scaled) @test(sake::guests japan::outlinetm::the_japanese_host_matches_windows) @test(sake::guests japan::widefont::the_japanese_host_matches_windows)
#[must_use]
    pub fn signed(self, units: i32) -> Option<i32> {
        if self.upm == 0 {
            return None;
        }
        i32::try_from(nearest(i64::from(units).checked_mul(i64::from(self.ppem))?, Over(i64::from(self.upm)))).ok()
    }

    /// em の `divisor` 分の 1 の画素。
    ///
    /// # 契約
    /// - 拒む: `divisor` が 0 か、[`Em::signed`] が拒むなら `None`
    /// - 後: [`Em::signed`] @kani(gdi_em_portion) @test(sake::guests japan::outlinetm::the_japanese_host_matches_windows)
    #[must_use]
    pub fn portion(self, divisor: u16) -> Option<i32> {
        self.signed(i32::from(self.upm.checked_div(divisor)?))
    }

    /// 等幅の面の全角 (平均の幅の 2 倍) かを見て、素の画素の数と、平均の幅の画素の数の 2 倍を答える。全角でなければ二つは同じ。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `None`
    /// - 後: [`Em::unsigned`] の値 @kani(gdi_em_widened) @test(sake::guests textsys::the_default_host_matches_windows)
    #[must_use]
    pub fn widened(self, glyph: Glyph) -> Option<Widths> {
        let Glyph { units, average, fixed } = glyph;
        let average = u32::try_from(average).ok();
        let half = average.filter(|average| fixed && average.checked_mul(2) == Some(units));
        let plain = self.unsigned(units)?;
        let twice = match half {
            Some(average) => self.unsigned(average)?.checked_mul(2)?,
            None => plain,
        };
        Some(Widths { plain, twice })
    }
}

/// 幅を測るグリフ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Glyph {
    /// 送り幅 (em の単位)。
    pub units: u32,
    /// 面の平均の幅 (em の単位)。
    pub average: i32,
    /// 等幅の面か。
    pub fixed: bool,
}

/// [`Em::widened`] の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Widths {
    /// 素の画素の数。
    pub plain: i32,
    /// 全角を半角の 2 倍にした画素の数。
    pub twice: i32,
}

/// 横の em の画素の数: 論理フォントの幅 `width` が 0 なら縦 `y` と同じ、正なら平均の幅が `width` 画素になる大きさ。
///
/// # 契約
/// - 拒む: 負の幅か、割り切れない大きさ (測っていない) か、平均の幅が正でなければ `None`
/// - 後: 平均の幅 `average` (em の単位 `upm`) が `width` 画素ちょうどになる em の画素の数 @kani(gdi_system_across) @test(sake::guests japan::glyphbold::the_japanese_host_matches_windows)
#[must_use]
pub fn across(width: i32, y: u32, average: i16, upm: u16) -> Option<u32> {
    let (width, average) = (u32::try_from(width).ok()?, u32::from(u16::try_from(average).ok()?));
    if width == 0 {
        return Some(y);
    }
    let units = width.checked_mul(u32::from(upm))?;
    (units.checked_rem(average)? == 0).then(|| units.checked_div(average))?
}

/// 行の基線から上と下の画素の数 (tmAscent と tmDescent)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rows {
    /// 基線から上。
    pub ascent: i32,
    /// 基線から下。
    pub descent: i32,
}

impl Rows {
    /// 行の高さ (tmHeight)。
    ///
    /// # 契約
    /// - 拒む: 溢れれば `None`
    /// - 後: 上と下の和 @kani(gdi_rows_height) @test(the_pgothic_dialog_font_has_measured_base_units)
    #[must_use]
    pub const fn height(self) -> Option<i32> {
        self.ascent.checked_add(self.descent)
    }

    /// 内部の行間 (tmInternalLeading): 行の高さから em の画素の数 `ppem` を引いた値。
    ///
    /// # 契約
    /// - 拒む: 溢れれば `None`
    /// - 後: 高さと `ppem` の差 @kani(gdi_rows_leading) @test(sake::guests sysfont::the_default_host_matches_windows)
    #[must_use]
    pub const fn leading(self, ppem: i32) -> Option<i32> {
        match self.height() {
            Some(height) => height.checked_sub(ppem),
            None => None,
        }
    }

    /// 基線が原点、上が正の行の下端 (下の画素の数の符号を変えたもの)。
    ///
    /// # 契約
    /// - 後: 下の符号を変えた値 (最小の値は最大の値) @kani(gdi_rows_bottom) @test(sake::guests glyphforms::the_default_host_matches_windows)
    #[must_use]
    pub fn bottom(self) -> i64 {
        i64::from(self.descent).wrapping_neg()
    }
}

/// usWinAscent と、usWinAscent と usWinDescent の和。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WinLine {
    /// usWinAscent。
    pub ascent: u32,
    /// usWinAscent + usWinDescent。
    pub line: u32,
}

impl WinLine {
    /// 上と下の画素の数。
    ///
    /// # 契約
    /// - 拒む: 和が上より小さいか、[`Em::unsigned`] が拒むなら `None`
    /// - 後: 上と下の em の単位を画素にした値 @kani(gdi_win_rows) @test(sake::guests textsys::the_default_host_matches_windows)
    #[must_use]
    pub fn rows(self, em: Em) -> Option<Rows> {
        let below = self.line.checked_sub(self.ascent)?;
        Some(Rows { ascent: em.unsigned(self.ascent)?, descent: em.unsigned(below)? })
    }
}

/// 太字の合成なら 1 画素広げた送り幅 `width`。
///
/// # 契約
/// - 拒む: 溢れれば `None`
/// - 後: 太字の合成でも、画素の数が 0 の送り幅は 0 のまま @kani(gdi_emboldened) @test(sake::guests uspkeep::the_default_host_matches_windows)
#[must_use]
pub fn emboldened(width: i32, bold: bool) -> Option<i32> {
    width.checked_add(i32::from(bold && width != 0))
}

/// 太字の合成で、測った画素の幅 `width` を 1 広げる (幅 0 も広げる)。
///
/// # 契約
/// - 後: 太字なら 1 を足した値 (最大の値は超えない) @kani(gdi_bolder) @test(sake::guests textink::the_default_host_matches_windows)
#[must_use]
pub fn bolder(width: i32, bold: bool) -> i32 {
    width.saturating_add(i32::from(bold))
}

/// 太字の合成で縮める em の画素の数: ずらす画素の数と、縮めた em の画素の数。
///
/// # 契約
/// - 拒む: 縮めると 0 未満なら `None`
/// - 後: [`emboldening`] の分だけ縮めた em @kani(gdi_shrunk) @test(sake::guests japan::widefont::the_japanese_host_matches_windows)
#[must_use]
pub fn shrunk(ppem: u32) -> Option<(u32, u32)> {
    let (over, up) = emboldening(ppem);
    Some((over, ppem.checked_sub(up)?))
}

/// 黒い箱の左端と幅。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    /// 左端。
    pub left: i32,
    /// 幅。
    pub width: i32,
}

impl Span {
    /// 送り幅 `advance` の字の箱が、左か右へはみ出すか (GetCharABCWidths の A か C が負)。
    ///
    /// # 契約
    /// - 拒む: 右端が 32 ビットに収まらなければ `None`
    /// - 後: A か C が負 @kani(gdi_span_overhangs) @test(sake::guests d3dxjoin::the_default_host_matches_windows)
    #[must_use]
    pub const fn overhangs(self, advance: i32) -> Option<bool> {
        match self.left.checked_add(self.width) {
            Some(right) => Some(self.left < 0 || right > advance),
            None => None,
        }
    }
}
