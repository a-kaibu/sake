//! Edit の自動補完 (`SHAutoComplete`)。
//!
//! Windows 実機 (808、guest/comboedit.golden の autocomplete): COM を初期化していないスレッドで、ダイアログの CBS_DROPDOWN の
//! ComboBox の中の Edit に SHAutoComplete(Edit, SHACF_FILESYS_ONLY) を呼ぶと (体験版 206195984562 の WinRAR の自己解凍書庫の
//! 手順)、E_OUTOFMEMORY (0x8007000E) を返し、最後のエラーを 298 (ERROR_TOO_MANY_POSTS) にする。ダイアログの手続きには何も
//! 送らず、Edit の手続き (GWL_WNDPROC) は替えず、新しい DLL (browseui・ieframe・shdocvw・propsys・windows.storage・oleaut32・
//! clbcatq) も読み込まない (二度の実行で同じ)。自動補完のオブジェクトは COM で作るので、作れずに何も付けない。

use sake_winapi::args::{Hwnd, Number};
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use crate::cases::ShlwapiCase;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// SHACF_FILESYS_ONLY。
const SHACF_FILESYS_ONLY: u32 = 0x0000_0010;
/// E_OUTOFMEMORY。
const E_OUTOFMEMORY: u32 = 0x8007_000E;

/// 呼んだスレッドと、そのウィンドウ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Probe(pub Hwnd);

/// [`Probe`] の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Found {
    /// ウィンドウはこのスレッドの Edit のコントロール。
    pub edit: bool,
    /// このスレッドは COM を初期化した。
    pub com: bool,
}

impl Ask for Probe {
    type Reply = Found;
}

/// 旗 `flags` と、見つかったもの `found` から、何も付けない答え。
///
/// # 契約
/// - 拒む: SHACF_FILESYS_ONLY の他の旗、Edit でないウィンドウ、COM を初期化したスレッドは `Err` の使い方 (この順に確かめる)
/// - 後: 測った形なら E_OUTOFMEMORY @kani(autocomplete_refusals) @test(sake::guests comboedit::the_default_host_matches_windows)
///
/// # Errors
///
/// 測っていない使い方。
pub const fn unattached(flags: u32, Found { edit, com }: Found) -> Result<u32, ShlwapiCase> {
    if flags != SHACF_FILESYS_ONLY {
        return Err(ShlwapiCase::UnmeasuredAutoCompleteFlags);
    }
    if !edit {
        return Err(ShlwapiCase::UnmeasuredAutoCompleteWindow);
    }
    if com {
        return Err(ShlwapiCase::AutoCompleteWithCom);
    }
    Ok(E_OUTOFMEMORY)
}

/// `SHAutoComplete(Edit, 旗)`。
///
/// # 契約
/// - 拒む: [`unattached`] の拒む使い方は `Refused`
/// - 後: 何も付けずに E_OUTOFMEMORY を返し、最後のエラーを ERROR_TOO_MANY_POSTS にする @test(sake-shlwapi-core::autocomplete tests::only_the_measured_shape_answers) @test(sake::guests comboedit::the_default_host_matches_windows)
pub struct AutoComplete;

impl Operation for AutoComplete {
    type Args = (Hwnd, Number);
    type State<'a> = ();
    type Ask = Probe;
    type Next = u32;

    fn start((): (), (hwnd, flags): (Hwnd, Number)) -> Result<Step<Probe, u32>, Halt> {
        Ok(Step::Ask(Probe(hwnd), flags.0))
    }

    fn resume((): (), flags: u32, found: Found) -> Result<Step<Probe, u32>, Halt> {
        let answer = unattached(flags, found).map_err(|case| Halt::Refused(case.into()))?;
        Ok(Step::Done(Answer::fail(WinError::TOO_MANY_POSTS, answer)))
    }
}
