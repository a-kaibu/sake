//! 段の並びのうち、画素に出る答えを作る演算を選ぶ。
//!
//! 節: D3D8.TEX.SUMS (標本の和の端数の扱いは、答えを作る演算だけで決まる)。

use super::super::texture::Sums;
use super::{Combine, Operation, Part, Share, Source, Stage, Step};

/// 後の段か画素に読まれる、段の答えの部分。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Wanted {
    /// 色。
    color: bool,
    /// アルファ。
    alpha: bool,
}

impl Combine {
    /// 引数の一つを選ぶだけの演算か。
    ///
    /// # 契約
    /// - 後: SELECTARG1 と SELECTARG2 なら真 @test(sake::guests d3d8rules::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self) -> bool)]
    const fn picks(&self) -> bool {
        matches!(self.operation, Operation::First { ahead: false } | Operation::Second)
    }

    /// 演算が読む、前の段の答えの部分。`part` は作る部分。
    ///
    /// # 契約
    /// - 後: CURRENT の引数と演算の割合の読む部分 @test(sake::guests d3d8rules::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, Part) -> Wanted)]
    fn before(&self, part: Part) -> Wanted {
        let mut read = Wanted { color: false, alpha: self.operation == Operation::Mix(Share::Current) };
        for argument in self.arguments.iter().flatten().filter(|argument| argument.source == Source::Current) {
            let is_alpha = argument.replicate || part == Part::Alpha;
            read.color |= !is_alpha;
            read.alpha |= is_alpha || matches!(self.operation, Operation::Pair(_));
        }
        read
    }
}

impl Stage<'_> {
    /// 答えの部分 `wanted` を作る演算と、その作る部分。
    ///
    /// # 契約
    /// - 後: 読まれる部分の演算だけ。DOTPRODUCT3 の色の演算は、アルファも作る @test(sake::guests d3d8rules::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, Wanted) -> [Option<(&Combine, Part)>; _])]
    fn live(&self, wanted: Wanted) -> [Option<(&Combine, Part)>; 2] {
        let is_dot = self.color.operation == Operation::Dot;
        let color = (wanted.color || wanted.alpha && is_dot).then_some((&self.color, Part::Color));
        [color, (wanted.alpha && !is_dot).then_some((&self.alpha, Part::Alpha))]
    }

    /// 答えの部分 `wanted` を作るために読む、前の段の答えの部分。
    ///
    /// # 契約
    /// - 後: 作る演算の [`Combine::before`] を合わせたもの @test(sake::guests d3d8rules::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, Wanted) -> Wanted)]
    fn before(&self, wanted: Wanted) -> Wanted {
        let mut read = Wanted { color: false, alpha: false };
        for (combine, part) in self.live(wanted).into_iter().flatten() {
            let Wanted { color, alpha } = combine.before(part);
            read = Wanted { color: read.color || color, alpha: read.alpha || alpha };
        }
        read
    }
}

/// 段の並び `steps` の、標本の和の端数の扱い。
///
/// # 契約
/// - 後: 最後の段から読まれる部分をたどり、作る演算が全て引数を選ぶだけなら `Floored`、他は `Kept` @test(sake::guests d3d8rules::the_default_host_matches_windows)
#[flux_rs::spec(fn(&[Step]) -> Sums)]
pub(super) fn sums(steps: &[Step<'_>]) -> Sums {
    let mut wanted = Wanted { color: true, alpha: true };
    for step in steps.iter().rev() {
        if !step.stage.live(wanted).iter().flatten().all(|(combine, _)| combine.picks()) {
            return Sums::Kept;
        }
        wanted = step.stage.before(wanted);
    }
    Sums::Floored
}
