//! Direct3DCreate8・9 に共通の、IDirect3D を作る頼みと、最後のエラーの消し方。

use sake_save::Save;
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Ask, Step};

#[cfg(test)]
mod tests;

/// 参照 1 の新しい IDirect3D を作る頼み。答えは番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NewFactory;

impl Ask for NewFactory {
    type Reply = u32;
}

/// 作った後の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Made {
    /// 最後のエラーを 0 にする呼び出しか。
    pub first: bool,
}

/// 答え `value`。`first` は最後のエラーを 0 にする。
const fn answer(first: bool, value: u32) -> Answer {
    if first { Answer::fail(WinError::SUCCESS, value) } else { Answer::new(value) }
}

/// 版を受ける (`known`) なら作る頼みを出し、受けなければ NULL。
///
/// # 契約
/// - 後: 受ける版なら作る頼み、他は NULL。`made.first` は最後のエラーを 0 にする @test(tests::a_factory_is_made_only_for_a_known_version)
#[must_use]
pub const fn open(made: Made, known: bool) -> Step<NewFactory, Made> {
    if known { Step::Ask(NewFactory, made) } else { Step::Done(answer(made.first, 0)) }
}

/// 作れた番地の答え。
///
/// # 契約
/// - 後: 番地 `factory`。[`open`] に渡した `made.first` は最後のエラーを 0 にする @test(tests::a_factory_is_made_only_for_a_known_version)
#[must_use]
pub const fn opened(Made { first }: Made, factory: u32) -> Step<NewFactory, Made> {
    Step::Done(answer(first, factory))
}
