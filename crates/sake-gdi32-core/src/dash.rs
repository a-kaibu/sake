//! DC に選んだペンと破線の位相 (guest/gdidash.golden と kikizake の GDI.PEN.STYLE)。

use sake_num::Clamped;
use sake_raster::gdi::styled::UserRuns;
use sake_save::Save;

#[cfg(test)]
mod tests;

/// 描画が破線の位相 (引いた画素の数) をどこから数え、数え直しの印をどうするか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// 0 から数え直す: Polyline・PolyBezier・Polygon・Ellipse・RoundRect。
    Afresh,
    /// 0 から数え直すが、数え直しの印は残す: Rectangle・Arc・Chord・Pie。
    Framed,
    /// 前の描画に続ける。数え直しの印があれば 0 から: LineTo・PolylineTo・PolyBezierTo・ArcTo。
    Onward,
}

/// DC に選んだペンと破線の位相。`H` はペンを見分ける値。位相は選んだだけでは変わらず、別のペンを描画に使ったときに 0 へ戻る。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct ChosenPen<H> {
    /// 選んでいるペン。
    #[save(1)]
    handle: H,
    /// 最後に描画に使ったペン。
    #[save(2)]
    used: H,
    /// `used` のペンで、前の描画の始まりから引いた画素の数。
    #[save(3)]
    drawn: u32,
    /// 位置を動かしてから、[`Phase::Framed`] の他に何も引いていないか。
    #[save(4)]
    moved: bool,
}

impl<H: Copy + PartialEq> ChosenPen<H> {
    /// 選んだばかりのペン。
    ///
    /// # 契約
    /// - 後: 位相が 0 の `handle` @test(sake::guests gdidash::the_default_host_matches_windows)
    #[must_use]
    pub const fn new(handle: H) -> ChosenPen<H> {
        ChosenPen { handle, used: handle, drawn: 0, moved: false }
    }

    /// 選んでいるペンのハンドル。
    ///
    /// # 契約
    /// - 後: 最後に選んだハンドル @test(sake::guests gdiline::the_default_host_matches_windows)
    #[must_use]
    pub const fn handle(self) -> H {
        self.handle
    }

    /// 次に `handle` を選んだペン。
    ///
    /// # 契約
    /// - 後: 描画に使うまで、前のペンの位相は残る @test(sake::guests gdidash::the_default_host_matches_windows)
    #[must_use]
    pub const fn chosen(self, handle: H) -> ChosenPen<H> {
        ChosenPen { handle, ..self }
    }

    /// 選んでいるペンを描画に使う。
    ///
    /// # 契約
    /// - 後: 前に使ったペンと違えば位相は 0 @test(sake::guests gdidash::the_default_host_matches_windows)
    pub fn apply(&mut self) {
        if self.used != self.handle {
            self.used = self.handle;
            self.drawn = 0;
        }
    }

    /// MoveToEx の後のペン。
    ///
    /// # 契約
    /// - 後: 次に続けて引く線は位相 0 から始まる @test(sake::guests gdidash::the_default_host_matches_windows)
    pub const fn restart(&mut self) {
        self.moved = true;
    }

    /// `phase` の描画が `count` 個の画素を引く。答えは最初の画素の位相。
    ///
    /// # 契約
    /// - 後: [`Phase::Framed`] を挟んでも、MoveToEx の後に続ける線は 0 から始まる @test(sake::guests gdidash::the_default_host_matches_windows)
    pub const fn advance(&mut self, phase: Phase, count: u32) -> u32 {
        let start = match phase {
            Phase::Onward if !self.moved => self.drawn,
            Phase::Onward | Phase::Afresh | Phase::Framed => 0,
        };
        self.moved = self.moved && matches!(phase, Phase::Framed);
        self.drawn = start.wrapping_add(count);
        start
    }
}

/// 化粧のペンの破線の模様 (点灯・消灯の画素数の並び。kikizake lines の golden/lines-32 で実機から測った規則)。実線なら空。
/// PS_USERSTYLE の長さは 3 画素が単位 (guest/gdiwidedash.golden)。
///
/// # 契約
/// - 後: 偶数個の画素数 @test(each_style_has_its_measured_pattern)
#[must_use]
pub fn dash_pattern(style: u32, user: &UserRuns) -> Vec<u64> {
    let fixed: &[u64] = match style {
        1 => &[18, 6],
        2 => &[3, 3],
        3 => &[9, 6, 3, 6],
        4 => &[9, 3, 3, 3, 3, 3],
        7 => return user.cycle(3),
        8 => &[1, 1],
        _ => &[],
    };
    fixed.to_vec()
}

/// 位相 `start` から数えて `index` 番目の画素が灯くか ([`dash_lit`])。
#[must_use]
pub fn lit_after(pattern: &[u64], start: u32, index: usize) -> bool {
    dash_lit(pattern, start.wrapping_add(u32::clamped(index)))
}

/// 破線の位相 `phase` (進んだ画素数) で画素が灯くか。点灯と消灯の帯を繰り返す。
#[must_use]
pub fn dash_lit(pattern: &[u64], phase: u32) -> bool {
    let period = pattern.iter().fold(0u64, |sum, &run| sum.saturating_add(run));
    let Some(mut rest) = u64::from(phase).checked_rem(period) else { return true };
    for (index, run) in pattern.iter().enumerate() {
        if rest < *run {
            return index % 2 == 0;
        }
        rest = rest.saturating_sub(*run);
    }
    true
}
