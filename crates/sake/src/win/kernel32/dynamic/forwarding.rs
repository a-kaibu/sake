//! export が別の DLL への回送の DLL と、その名前を引き当てたときに読み込まれる回送先。

use super::paths::{KEPT, keep_user32};
use super::TableModules;
use crate::win::error::WinError;

/// export が別の DLL への回送の DLL。Windows は、その名前を最初に引き当てたとき (import に書かれていれば起動のとき) に回送先を読み込む。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Forwarding {
    /// 回送の DLL (".dll" を外した小文字)。
    pub(super) name: &'static str,
    /// 引き当てた後に読み込まれている DLL。
    pub brings: &'static str,
    /// それを初めて読み込んだ後の最後のエラー。
    pub left: WinError,
}

/// 測った回送の DLL。usp10 は guest/loadusp.golden の ScriptItemize (user32 を import する guest/dxfont.golden の scripts.error は変わらない)。
/// xaudio2_8 は guest/loadfwd.golden。
pub(super) const FORWARDING: [Forwarding; 2] = [
    Forwarding { name: "usp10", brings: "user32", left: WinError::SXS_KEY_NOT_FOUND },
    Forwarding { name: "xaudio2_8", brings: "xaudio2_9", left: WinError::SUCCESS },
];

/// `stem` が回送の DLL なら、名前を引き当てた後に読み込まれている DLL。
///
/// # 契約
/// - 拒む: 測った回送の DLL でなければ `None`
/// - 後: [`FORWARDING`] の DLL とその後の最後のエラー @test(sake::guests loadusp::the_default_host_matches_windows) @test(sake::guests loadfwd::the_default_host_matches_windows)
#[must_use]
pub fn found(stem: &str) -> Option<Forwarding> {
    FORWARDING.into_iter().find(|known| known.name == stem)
}

/// 名前を引き当てた回送の DLL `stem` の回送先が [`KEPT`] の DLL なら、放さないものにする。
///
/// # 契約
/// - 後: 回送先が [`KEPT`] の DLL なら [`keep_user32`]、他は何も変えない @test(forwarded_kept_dlls_stay)
/// - 変える: modules
pub fn keep(modules: &mut TableModules, stem: &str) {
    if found(stem).is_some_and(|known| KEPT.iter().any(|&(kept, ..)| kept == known.brings)) {
        keep_user32(modules);
    }
}

