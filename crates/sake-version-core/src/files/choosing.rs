//! 実行ファイルの資源から版の情報を選ぶ。Windows 実機 (guest/verlangpick.golden) で測った。
//!
//! 引くのは種類 RT_VERSION・名前 1 の資源で、言語の選び方は言語を指定しない FindResource と同じ ([`pick`])。無ければ、名前が無いだけでも
//! ERROR_RESOURCE_TYPE_NOT_FOUND。

#[cfg(test)]
mod tests;

use sake_kernel32_core::codepage::CodePage;
use sake_kernel32_core::locale::calls::threads::locale_of;
use sake_kernel32_core::resources::{Picked, Screen, Wanted, pick};
use sake_pe::{Data, Key, Resources};

/// 版の情報の資源の種類 (RT_VERSION)。
const RT_VERSION: Key = Key::Id(16);
/// 版の情報の資源の名前 (VS_VERSION_INFO)。
const VS_VERSION_INFO: Key = Key::Id(1);

/// 選んだ結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chosen {
    /// この葉。
    At(Data),
    /// 版の情報が無い。
    Absent,
    /// 言語の選び方を測っていない組み合わせ。
    Unmeasured,
}

/// 画面の言語 `screen` で、資源 `resources` (無ければ `None`) の版の情報を選ぶ。
///
/// # 契約
/// - 後: 名前 1 の版の情報の言語の一つ。無ければ [`Chosen::Absent`] @test(prop_the_chosen_data_is_a_version_of_the_resources)
#[must_use]
pub fn choose(resources: Option<&Resources>, screen: Screen) -> Chosen {
    let Some(resources) = resources else { return Chosen::Absent };
    let found = resources.languages(&RT_VERSION, &VS_VERSION_INFO);
    let mut languages = Vec::new();
    for data in found {
        languages.push(data.language);
    }
    match pick(&languages, Wanted(0), screen) {
        Picked::At(at) => match found.get(at) {
            Some(data) => Chosen::At(*data),
            None => Chosen::Absent,
        },
        Picked::Missing => Chosen::Absent,
        Picked::Unmeasured => Chosen::Unmeasured,
    }
}

/// ANSI のコードページ `page` の機械の画面の言語。
///
/// # 契約
/// - 後: コードページの地域の言語 @test(prop_the_chosen_data_is_a_version_of_the_resources)
#[must_use]
pub const fn screen_of(page: CodePage) -> Screen {
    let [low, high, ..] = locale_of(page).to_le_bytes();
    Screen(u16::from_le_bytes([low, high]))
}
