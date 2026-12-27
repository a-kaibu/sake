//! 段の並びのうち、画素に出る答えを作る演算を選ぶ。
//!
//! 節: D3D8.TEX.SUMS (標本の和の端数の扱いは、答えを作る演算だけで決まる)。

use super::super::texture::Sums;
use super::{Combine, Destination, Operation, Part, Share, Source, Stage, Step};

/// 後の段か画素に読まれる、段の答えの部分。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Wanted {
    /// 色。
    color: bool,
    /// アルファ。
    alpha: bool,
}

impl Wanted {
    /// どちらかが読む部分。
    ///
    /// # 契約
    /// - 後: 色とアルファの、それぞれの論理和 @test(sake::guests d3d8rules::the_default_host_matches_windows)
    const fn or(self, other: Wanted) -> Wanted {
        Wanted { color: self.color || other.color, alpha: self.alpha || other.alpha }
    }
}

impl Combine {
    /// 引数の一つを選ぶだけの演算か。
    ///
    /// # 契約
    /// - 後: SELECTARG1 と SELECTARG2 なら真 @test(sake::guests d3d8rules::the_default_host_matches_windows)
    const fn picks(&self) -> bool {
        matches!(self.operation, Operation::First { ahead: false } | Operation::Second)
    }

    /// 演算が読む、前の段の答えの部分。`part` は作る部分。
    ///
    /// # 契約
    /// - 後: CURRENT の引数と演算の割合の読む部分 @test(sake::guests d3d8rules::the_default_host_matches_windows)
    fn before(&self, part: Part, register: Destination) -> Wanted {
        let (source, shared) = match register {
            Destination::Current => (Source::Current, self.operation == Operation::Mix(Share::Current)),
            Destination::Temp => (Source::Temp, false),
        };
        let mut read = Wanted { color: false, alpha: shared };
        for argument in self.arguments.iter().flatten().filter(|argument| argument.source == source) {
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
    /// - 後: 読まれる部分の演算だけ。DOTPRODUCT3 の色の演算は、アルファも作る。アルファの DISABLE は演算ではない @test(sake::guests d3d8rules::the_default_host_matches_windows) @test(sake::guests d3d8temp::the_default_host_matches_windows)
    fn live(&self, wanted: Wanted) -> [Option<(&Combine, Part)>; 2] {
        let is_dot = self.color.operation == Operation::Dot;
        let color = (wanted.color || wanted.alpha && is_dot).then_some((&self.color, Part::Color));
        [color, (wanted.alpha && !is_dot && self.alpha.operation != Operation::Disable).then_some((&self.alpha, Part::Alpha))]
    }

    /// 答えの部分 `wanted` を作るために読む、前の段の答えの部分。
    ///
    /// # 契約
    /// - 後: 作る演算の [`Combine::before`] を合わせたもの @test(sake::guests d3d8rules::the_default_host_matches_windows)
    fn before(&self, wanted: Wanted, register: Destination) -> Wanted {
        let mut read = Wanted { color: false, alpha: false };
        for (combine, part) in self.live(wanted).into_iter().flatten() {
            let Wanted { color, alpha } = combine.before(part, register);
            read = read.or(Wanted { color, alpha });
        }
        // アルファの演算が DISABLE の段は、CURRENT のアルファを置き場へ写す。
        let carried = wanted.alpha && self.alpha.operation == Operation::Disable && self.color.operation != Operation::Dot;
        read.alpha |= carried && register == Destination::Current;
        read
    }
}

/// 段の並び `steps` の、標本の和の端数の扱い。
///
/// # 契約
/// - 後: 最後の段の答えから、CURRENT と TEMP の読まれる部分をたどり、作る演算が全て引数を選ぶだけなら `Floored`、他は `Kept` @test(sake::guests d3d8temp::the_default_host_matches_windows)
pub(super) fn sums(steps: &[Step<'_>]) -> Sums {
    let none = Wanted { color: false, alpha: false };
    let mut current = none;
    let mut temp = none;
    for (back, step) in steps.iter().rev().enumerate() {
        let into = step.stage.into;
        let held = match into {
            Destination::Current => &mut current,
            Destination::Temp => &mut temp,
        };
        // この段が置くので、前の段の同じ置き場の値は読まれない。最後の段の答えは全て画素に出る。
        let wanted = if back == 0 { Wanted { color: true, alpha: true } } else { std::mem::replace(held, none) };
        if !step.stage.live(wanted).iter().flatten().all(|(combine, _)| combine.picks()) {
            return Sums::Kept;
        }
        current = current.or(step.stage.before(wanted, Destination::Current));
        temp = temp.or(step.stage.before(wanted, Destination::Temp));
    }
    Sums::Floored
}
