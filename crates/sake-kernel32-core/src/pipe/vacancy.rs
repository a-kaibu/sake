//! 名前のパイプに空きがあるかの決め方 (WaitNamedPipe と CreateFile)。Windows 実機との照合は sake の guest/npopen.c の縦断試験。

use super::link::Stage;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 待たずに決まる空き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Vacancy {
    /// 相手を待っているパイプがある。
    Free,
    /// その名前のパイプが無い。
    Missing,
}

/// 段階の並び `stages` の空き (名前の違うパイプと、サーバーの端が閉じたパイプは `None`)。
///
/// # 契約
/// - 拒む: 名前のパイプがあっても空きが無ければ `None`
/// - 後: 相手を待っている段階があれば [`Vacancy::Free`]、一つも段階が無ければ [`Vacancy::Missing`] @kani(pipe_vacancy) @test(vacancy_matches_the_listing)
///
/// 篩型で絞らない: 並びはどの長さでも (一つずつ見るだけ)
pub fn judged(stages: impl Iterator<Item = Option<Stage>>) -> Option<Vacancy> {
    let mut served = false;
    for stage in stages.flatten() {
        if stage == Stage::Listening {
            return Some(Vacancy::Free);
        }
        served = true;
    }
    if served { None } else { Some(Vacancy::Missing) }
}
