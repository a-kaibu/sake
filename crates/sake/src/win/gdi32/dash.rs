//! DC に選んだペンと破線の位相 (guest/gdidash.golden と kikizake の GDI.PEN.STYLE)。

use super::Hgdi;

/// 描画が破線の位相 (引いた画素の数) をどこから数え、数え直しの印をどうするか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Phase {
    /// 0 から数え直す: Polyline・PolyBezier と、Rectangle でない図形。
    Afresh,
    /// 0 から数え直すが、数え直しの印は残す: Rectangle。
    Framed,
    /// 前の描画に続ける。数え直しの印があれば 0 から: LineTo・PolylineTo・PolyBezierTo・ArcTo。
    Onward,
}

/// DC に選んだペンと、そのペンで引いた破線の位相。別のペンを選ぶと位相も新しくなる。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChosenPen {
    /// 選んでいるペン。
    handle: Hgdi,
    /// 前の描画の始まりから引いた画素の数。
    drawn: u32,
    /// 位置を動かしてから、Rectangle の他に何も引いていないか。
    moved: bool,
}

impl ChosenPen {
    /// 選んだばかりのペン。
    ///
    /// # 契約
    /// - 後: 位相が 0 の `handle` @test(sake::guests gdidash::the_default_host_matches_windows)
    pub const fn new(handle: Hgdi) -> ChosenPen {
        ChosenPen { handle, drawn: 0, moved: false }
    }

    /// 選んでいるペンのハンドル。
    ///
    /// # 契約
    /// - 後: 最後に選んだハンドル @test(sake::guests gdiline::the_default_host_matches_windows)
    #[must_use]
    pub const fn handle(self) -> Hgdi {
        self.handle
    }

    /// 次に `handle` を選んだペン。
    ///
    /// # 契約
    /// - 後: 同じハンドルなら位相は残り、違えば 0 @test(sake::guests gdidash::the_default_host_matches_windows)
    #[must_use]
    pub fn chosen(self, handle: Hgdi) -> ChosenPen {
        if self.handle == handle { self } else { ChosenPen::new(handle) }
    }

    /// MoveToEx の後のペン。
    ///
    /// # 契約
    /// - 後: 次に続けて引く線は位相 0 から始まる @test(sake::guests gdidash::the_default_host_matches_windows)
    pub(super) const fn restart(&mut self) {
        self.moved = true;
    }

    /// `phase` の描画が `count` 個の画素を引く。答えは最初の画素の位相。
    ///
    /// # 契約
    /// - 後: Rectangle を挟んでも、MoveToEx の後に続ける線は 0 から始まる @test(sake::guests gdidash::the_default_host_matches_windows)
    pub(super) const fn advance(&mut self, phase: Phase, count: u32) -> u32 {
        let start = match phase {
            Phase::Onward if !self.moved => self.drawn,
            Phase::Onward | Phase::Afresh | Phase::Framed => 0,
        };
        self.moved = self.moved && matches!(phase, Phase::Framed);
        self.drawn = start.wrapping_add(count);
        start
    }
}

/// 破線の模様 (点灯・消灯の画素数の並び。kikizake lines の golden/lines-32 で実機から測った規則)。
pub(super) const fn dash_pattern(style: u32) -> &'static [u32] {
    match style {
        1 => &[18, 6],
        2 => &[3, 3],
        3 => &[9, 6, 3, 6],
        4 => &[9, 3, 3, 3, 3, 3],
        8 => &[1, 1],
        _ => &[],
    }
}

/// 破線の位相 `phase` (進んだ画素数) で画素が灯くか。点灯と消灯の帯を繰り返す。
pub(super) fn dash_lit(pattern: &[u32], phase: u32) -> bool {
    let period: u32 = pattern.iter().sum();
    if period == 0 {
        return true;
    }
    let mut rest = phase.checked_rem(period).unwrap_or(0);
    for (index, run) in pattern.iter().enumerate() {
        if rest < *run {
            return index % 2 == 0;
        }
        rest = rest.saturating_sub(*run);
    }
    true
}
