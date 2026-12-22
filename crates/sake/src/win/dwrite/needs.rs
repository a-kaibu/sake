//! dwrite が他の DLL とプロセス全体に頼むこと。dwrite の処理の関数が自分の状態 ([`super::Dwrite`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ (規則 ctx-needs)。

use super::Dwrite;
use crate::win::ctx::Ctx;

/// `handle` が画面の HMONITOR か (user32 の画面)。
///
/// # 契約
/// - 後: 画面の HMONITOR なら真 @test(sake::guests dwparams::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ハンドルはどの値でも (比べるだけ)
#[flux_rs::spec(fn(&Ctx<Dwrite>, u32) -> bool)]
pub(super) const fn is_monitor(_: &Ctx<'_, '_, Dwrite>, handle: u32) -> bool {
    handle == crate::win::user32::monitors::PRIMARY
}

/// `key` (小文字、`-` の区切り) が Windows の地域の表にある名前か (kernel32 の EnumSystemLocalesEx の表)。
///
/// # 契約
/// - 後: 大文字と小文字、`-` と `_` を区別せずに、表の名前と同じなら真 @test(sake::guests dwlocale::the_default_host_matches_windows)
///
/// 篩型で絞らない: 名前はどの並びでも (表と比べるだけ)
#[flux_rs::spec(fn(&[u16]) -> bool)]
pub(super) fn is_installed_locale(key: &[u16]) -> bool {
    crate::win::kernel32::localename::is_listed(key)
}
