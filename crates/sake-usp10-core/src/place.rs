//! グリフを置くときの、進みと並び全体の余白 (ScriptPlace)。
//!
//! 答えは Windows 実機 (guest/uspshape.golden と guest/uspmarks.golden) で測った。

use sake_num::{Absent, OrAbsent as _};
use crate::shape::{SHAPED, ZERO_WIDTH};

/// 端の余白を覚える細かさ。行の高さをこの数に分けた一つが単位。
const MARGIN_UNITS: i32 = 128;

/// ScriptShape の印のあるグリフが一つも無い列を、ScriptPlace が断る文字の種類 (guest/uspmarks.golden の「unmarked」に無い番号)。
const MARKS_WANTED: [u16; 66] = [
    1, 2, 3, 4, 5, 6, 11, 14, 15, 16, 17, 22, 24, 26, 27, 28, 29, 30, 31, 32, 34, 35,
    36, 37, 38, 39, 41, 42, 43, 44, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 57, 58, 59, 61,
    62, 63, 65, 66, 72, 73, 74, 77, 78, 83, 86, 88, 98, 105, 107, 109, 111, 114, 116, 119, 182, 195,
];

/// ScriptPlace が、文字の種類 `script` の、印 `visible` のグリフを置けるか。
///
/// # 契約
/// - 後: どれかのグリフに ScriptShape の印があるか、印を求めない文字の種類 @test(unmarked_runs_need_a_script_that_allows_them) @test(sake::guests uspmarks::the_default_host_matches_windows)
#[must_use]
#[flux_rs::spec(fn(u16, &[u16]) -> bool)]
pub fn placeable(script: u16, visible: &[u16]) -> bool {
    visible.iter().any(|mark| mark & SHAPED != 0) || !MARKS_WANTED.contains(&script)
}

/// 行の高さ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Height(pub i32);

/// グリフの並びの端の余白。行の高さ `height` の 128 分の 1 の数に直して覚え、画素に戻す。
///
/// どちらの割り算も、割る数の半分を足してから 0 へ切り捨てる。負の余白は 1 以上 0 へ近付く。
///
/// # 契約
/// - 拒む: 行の高さが 0 か、途中で溢れるなら `None`
/// - 後: 直して戻した余白。違いは二度の丸めの分まで @kani(usp10_edges_stay_beside_zero) @test(sake::guests uspshape::the_default_host_matches_windows)
#[must_use]
#[flux_rs::spec(fn(i32, Height) -> Option<i32>)]
pub fn margin(side: i32, height: Height) -> Option<i32> {
    let Height(height) = height;
    let units = side.checked_mul(MARGIN_UNITS)?.checked_add(height / 2)?.checked_div(height)?;
    Some(units.checked_mul(height)?.checked_add(MARGIN_UNITS / 2)? / MARGIN_UNITS)
}

/// 進みの和・前の余白・後ろの余白 `measured` を、行の高さ `height` の [`margin`] を通した ABC の幅にする。
///
/// # 契約
/// - 拒む: [`margin`] が無いか、溢れる幅なら `None`
/// - 後: 前と後ろは [`margin`] の値で、三つの和は進みの和 @test(the_three_widths_add_up_to_the_advances) @test(sake::guests uspshape::the_default_host_matches_windows)
#[must_use]
#[flux_rs::spec(fn([i32; 3], i32) -> Option<[i32; 3]>)]
pub fn edges(measured: [i32; 3], height: i32) -> Option<[i32; 3]> {
    let [total, before, after] = measured;
    let (before, after) = (margin(before, Height(height))?, margin(after, Height(height))?);
    Some([before, total.checked_sub(before)?.checked_sub(after)?, after])
}

/// 左から順に置いたグリフの並び。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Placed {
    steps: Vec<i32>,
    total: i32,
    before: Option<i32>,
    after: i32,
}

impl Placed {
    /// グリフの前の隙間・字の幅・後ろの隙間 `sides` を、印 `mark` で並べる。
    ///
    /// # 契約
    /// - 拒む: 溢れる幅なら `false` で何も変えない
    /// - 後: 進みは三つの和で、幅の無い印なら 0。前の余白は最初のグリフの、後ろの余白は最後のグリフのもの @test(the_three_widths_add_up_to_the_advances) @test(sake::guests uspshape::the_default_host_matches_windows)
    #[must_use]
    #[flux_rs::spec(fn(&mut Self, [i32; 3], u16) -> bool)]
    pub fn push(&mut self, sides: [i32; 3], mark: u16) -> bool {
        let [left, middle, right] = sides;
        let Some(wide) = left.checked_add(middle).and_then(|sum| sum.checked_add(right)) else { return false };
        let step = if mark & ZERO_WIDTH == 0 { wide } else { 0 };
        let Some(total) = self.total.checked_add(step) else { return false };
        self.total = total;
        self.before = self.before.or(Some(left));
        self.after = right;
        self.steps.push(step);
        true
    }

    /// グリフごとの詰め幅 `adds` を、進みとその和に足す。
    ///
    /// # 契約
    /// - 拒む: グリフと数が違うか、溢れるなら `false` で何も変えない
    /// - 後: 進みはそれぞれ詰め幅の分だけ、和は詰め幅の和の分だけ替わり、余白は同じ @test(kerning_moves_steps_and_total) @test(kerning_adds_to_each_step_and_the_total) @test(sake::guests uspkern::the_default_host_matches_windows)
    #[must_use]
    pub fn kern(&mut self, adds: &[i32]) -> bool {
        if adds.len() != self.steps.len() {
            return false;
        }
        let Some(steps) = self.steps.iter().zip(adds).map(|(step, add)| step.checked_add(*add)).collect::<Option<Vec<i32>>>() else {
            return false;
        };
        let Some(total) = adds.iter().try_fold(self.total, |sum, add| sum.checked_add(*add)) else { return false };
        self.steps = steps;
        self.total = total;
        true
    }

    /// 進みの和と、前と後ろの余白。
    ///
    /// # 契約
    /// - 後: グリフが無ければ前と後ろは 0 @test(the_three_widths_add_up_to_the_advances)
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> [i32; 3])]
    pub fn sides(&self) -> [i32; 3] {
        [self.total, self.before.absent(Absent::Unset, 0), self.after]
    }

    /// 置いたグリフの進み。
    ///
    /// # 契約
    /// - 後: 置いた順の進み @test(the_three_widths_add_up_to_the_advances)
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> &[i32])]
    pub fn steps(&self) -> &[i32] {
        &self.steps
    }
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
