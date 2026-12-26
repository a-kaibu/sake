//! 決定的シミュレーション試験 (DST) の骨組み。どの OS の世界にも共通の所だけを持つ: 種から世界を作る口 ([`World`])、性質を
//! 破った世界を小さくする [`explore`]、panic を失敗にする [`guarded`]、種から値を選ぶ関数。
//!
//! 世界の中身と確かめる性質は、OS ごとの crate (sake-dst-windows、sake-dst-unix) が持つ。使い方は docs/dst.md。

use std::ops::Range;
use std::panic::{AssertUnwindSafe, catch_unwind};

mod env;

pub use env::seeds;
pub use sake_harness::Rng;

/// 種から決まる一つの世界。
pub trait World: Clone + PartialEq + core::fmt::Debug {
    /// 種 `seed` の世界。同じ種は同じ世界。
    fn from_seed(seed: u64) -> Self;
    /// これより単純な世界 (何かを一つ既定に戻すか、取り除いたもの)。自分と同じものは含めない。
    fn simpler(&self) -> Vec<Self>;
}

/// `percent` % の確率で真。
pub fn chance(rng: &mut Rng, percent: u64) -> bool {
    rng.below(100) < percent
}

/// 桁が一様な `1..2^bits` の一つ。
pub fn scaled(rng: &mut Rng, bits: u64) -> u64 {
    let top = 1_u64 << rng.below(bits);
    top | rng.below(top)
}

/// `world` を一つずつ書き替えた世界のうち、元と違うもの。[`World::simpler`] の実装に使う。
pub fn changed<W: Clone + PartialEq>(world: &W, edits: &[&dyn Fn(&mut W)]) -> Vec<W> {
    edits
        .iter()
        .filter_map(|edit| {
            let mut other = world.clone();
            edit(&mut other);
            (other != *world).then_some(other)
        })
        .collect()
}

/// `run` の panic も失敗にする。
///
/// # Errors
///
/// `run` の失敗か、panic の内容。
pub fn guarded<T>(run: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    catch_unwind(AssertUnwindSafe(run)).unwrap_or_else(|panic| {
        let text = panic.downcast_ref::<&str>().map(|text| (*text).to_owned()).or_else(|| panic.downcast_ref::<String>().cloned());
        Err(format!("panic した: {}", text.unwrap_or_default()))
    })
}

/// 二つの出力が初めて違う行。
#[must_use]
pub fn first_difference(first: &[u8], second: &[u8]) -> String {
    let (first, second) = (String::from_utf8_lossy(first), String::from_utf8_lossy(second));
    let (mut first, mut second) = (first.lines(), second.lines());
    let mut line = 1_u64;
    loop {
        match (first.next(), second.next()) {
            (None, None) => return "\n出力の改行が違う".to_owned(),
            (one, other) if one != other => return format!("\n出力の {line} 行目: {one:?} と {other:?}"),
            _ => line = line.saturating_add(1),
        }
    }
}

/// 性質を破った世界。
#[derive(Debug)]
pub struct Failure<W> {
    /// 見つけた種。[`World::from_seed`] で初めの世界になる。
    pub seed: u64,
    /// 破れ方が残る限り小さくした世界。
    pub world: W,
    /// 小さくした世界の破れ方。
    pub reason: String,
}

impl<W: core::fmt::Debug> core::fmt::Display for Failure<W> {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(formatter, "種 {} で性質が破れた: {}\n小さくした指定: {:?}", self.seed, self.reason, self.world)
    }
}

/// `world` を、`fails` が破れ方を返し続ける限り小さくする。
fn shrink<W: World>(mut world: W, mut reason: String, fails: impl Fn(&W) -> Option<String>) -> (W, String) {
    while let Some((simpler, why)) = world.simpler().into_iter().find_map(|simpler| fails(&simpler).map(|why| (simpler, why))) {
        world = simpler;
        reason = why;
    }
    (world, reason)
}

/// 種 `seeds` の世界を順に `check` で確かめる。
///
/// # Errors
///
/// 初めに性質を破った世界を、小さくしたもの。
pub fn explore<W: World>(seeds: Range<u64>, check: impl Fn(&W) -> Result<(), String>) -> Result<(), Box<Failure<W>>> {
    for seed in seeds {
        let world = W::from_seed(seed);
        if let Err(reason) = check(&world) {
            let (world, reason) = shrink(world, reason, |world| check(world).err());
            return Err(Box::new(Failure { seed, world, reason }));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 数の集まりを世界にしたもの。
    #[derive(Clone, Debug, PartialEq, Eq)]
    struct Numbers(Vec<u64>);

    impl World for Numbers {
        fn from_seed(seed: u64) -> Numbers {
            let rng = &mut Rng::new(seed);
            Numbers((0..rng.below(6)).map(|_| scaled(rng, 4)).collect())
        }

        fn simpler(&self) -> Vec<Numbers> {
            (0..self.0.len()).map(|at| Numbers(self.0.iter().enumerate().filter(|(other, _)| *other != at).map(|(_, value)| *value).collect())).collect()
        }
    }

    #[test]
    fn a_failing_world_shrinks_to_what_breaks_it() {
        let found = explore::<Numbers>(0..1000, |world| if world.0.contains(&3) { Err("3 がある".to_owned()) } else { Ok(()) });
        let Err(failure) = found else { panic!("3 を含む世界が無い") };
        assert_eq!((failure.world, failure.reason), (Numbers(vec![3]), "3 がある".to_owned()));
    }

    #[test]
    fn a_panic_is_a_failure() {
        assert_eq!(guarded::<()>(|| panic!("壊れた")), Err("panic した: 壊れた".to_owned()));
        assert_eq!(guarded(|| Ok(1)), Ok(1));
    }

    #[test]
    fn only_edits_that_change_the_world_are_kept() {
        assert_eq!(changed(&1_u32, &[&|value| *value = 1, &|value| *value = 0]), vec![0]);
    }
}
