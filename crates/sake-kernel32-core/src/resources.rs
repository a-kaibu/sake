//! 言語がいくつもある資源のどれを引くか (guest/enumres.golden の find の行)。
//!
//! Windows 実機で測った規則:
//! - 言語を指定する (0・0x400・0x800 でない) と、その言語、その主な言語 (副言語 0)、言語なし (0) の順。どれも無ければ無い。
//! - 指定しない (0、FindResourceA も) なら、言語なし、画面の言語、その主な言語、ディレクトリの先頭の順。
//! - 0x400 (利用者の既定)・0x800 (システムの既定) なら、そのもの、画面の言語、その主な言語、言語なし、ディレクトリの先頭の順。スレッドの地域は画面の言語の後で引かれる (sake の
//!   スレッドの地域は画面の言語と同じ)。
//! - 画面の言語が英語 (米国) でない sake では、英語に落ちる段があるかを測っていないので、それで答えが変わるときは
//!   [`Picked::Unmeasured`]。

/// 英語 (米国)。
const ENGLISH: u16 = 0x0409;
/// 言語の主な言語の部分。
const PRIMARY: u16 = 0x03FF;

/// 引くときに指定された言語。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wanted(pub u16);

/// 画面の言語。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Screen(pub u16);

/// 引いた結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Picked {
    /// この番号の言語。
    At(usize),
    /// その言語の資源は無い。
    Missing,
    /// 測っていない組み合わせ。
    Unmeasured,
}

/// ディレクトリの順の言語 `available` から、`wanted` を引く。
///
/// # 契約
/// - 後: モジュールの説明の順で最初に有るもの @test(a_picked_language_is_listed_and_an_exact_one_wins) @test(sake::guests enumres::the_default_host_matches_windows)
#[must_use]
pub fn pick(available: &[u16], wanted: Wanted, screen: Screen) -> Picked {
    let find = |language: u16| available.iter().position(|each| *each == language);
    let Wanted(wanted) = wanted;
    let Screen(screen) = screen;
    if !matches!(wanted, 0 | 0x0400 | 0x0800) {
        return match find(wanted).or_else(|| find(wanted & PRIMARY)).or_else(|| find(0)) {
            Some(at) => Picked::At(at),
            None => Picked::Missing,
        };
    }
    let screened = || find(screen).or_else(|| find(screen & PRIMARY));
    let found = if wanted == 0 { find(0).or_else(screened) } else { find(wanted).or_else(screened).or_else(|| find(0)) };
    if let Some(at) = found {
        return Picked::At(at);
    }
    if available.is_empty() {
        return Picked::Missing;
    }
    match find(ENGLISH).or_else(|| find(ENGLISH & PRIMARY)) {
        Some(english) if screen != ENGLISH && english != 0 => Picked::Unmeasured,
        Some(_) | None => Picked::At(0),
    }
}

pub mod calls;
pub mod enumerate;
pub mod names;
#[cfg(test)]
mod tests;

/// 扱わない使い方。
fn refused(case: crate::cases::Kernel32Case) -> sake_winapi::step::Halt {
    sake_winapi::step::Halt::Refused(case.into())
}
