//! 協調の水準の指定と、獲得の前後の誤りの決まり。

use sake_save::Save;
use super::super::object::Edition;
use sake::win::error::WinError;
use sake::win::args::Hwnd;
use super::*;

/// 協調レベル。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(crate) enum Level {
    /// まだ据えていない (前面でなくても取得できる)。
    #[save(1)]
    Unset,
    /// DISCL_NONEXCLUSIVE | DISCL_BACKGROUND。
    #[save(2)]
    Background,
    /// DISCL_NONEXCLUSIVE | DISCL_FOREGROUND とそのウィンドウ。
    #[save(3)]
    Foreground(#[save(1)] Hwnd),
}

/// 前面のウィンドウと、装置の協調レベルのウィンドウが活性でなくなった回数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Front {
    /// このプロセスの前面のウィンドウ。
    pub(crate) hwnd: Option<Hwnd>,
    /// 協調レベルのウィンドウに WM_ACTIVATE (WA_INACTIVE) が届いた回数。協調レベルにウィンドウが無いか、もう無ければ `None`。
    pub(crate) losses: Option<u32>,
}

/// 取得の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Acquired {
    /// 返す値。
    pub(crate) result: u32,
    /// 前面のウィンドウに結び付けて (DISCL_FOREGROUND) 取得したか。
    pub(crate) foreground: bool,
}

/// 取得の前の、最後のエラーに効く様子 (DLL ごとに違う)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Before {
    /// dinput.dll。
    Classic {
        /// 他の dinput.dll の装置を取得しているか。
        others: bool,
    },
    /// dinput8.dll。
    Eight {
        /// このプロセスで初めての取得か。
        first: bool,
    },
}

/// 成功した取得の後の最後のエラー (`None` は変えない)。`foreground` は [`Acquired::foreground`]。
///
/// # 契約
/// - 拒む: 無し
/// - 後: dinput.dll は、他の装置を取得していなくて DISCL_FOREGROUND なら 0、他は ERROR_INVALID_HANDLE。dinput8.dll は、DISCL_FOREGROUND かプロセスで初めての取得なら 0、他は変えない @test(sake::guests dinput5::the_default_host_matches_windows) @test(sake::guests dinputfg::the_default_host_matches_windows) @test(sake::guests dinput8::the_default_host_matches_windows) @kani(dinput_last_errors)
pub(crate) const fn error_after_acquire(before: Before, foreground: bool) -> Option<WinError> {
    match (before, foreground) {
        (Before::Classic { others: false } | Before::Eight { .. }, true) | (Before::Eight { first: true }, false) => Some(WinError::SUCCESS),
        (Before::Classic { .. }, _) => Some(WinError::INVALID_HANDLE),
        (Before::Eight { first: false }, false) => None,
    }
}

/// 解放の答え `result` の後の最後のエラー (`None` は変えない)。
///
/// # 契約
/// - 拒む: 無し
/// - 後: dinput.dll の、取得していた装置の解放だけが ERROR_INVALID_HANDLE にする @test(sake::guests dinput5::the_default_host_matches_windows) @test(sake::guests dinputfg::the_default_host_matches_windows) @kani(dinput_last_errors)
pub(crate) const fn error_after_unacquire(edition: Edition, result: u32) -> Option<WinError> {
    match edition {
        Edition::Classic if result == DI_OK => Some(WinError::INVALID_HANDLE),
        Edition::Classic | Edition::Eight => None,
    }
}

/// SetCooperativeLevel の旗とウィンドウの答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LevelAnswer {
    /// 据えてよい協調レベル。
    Set(Level),
    /// 失敗の値。
    Fail(u32),
    /// Windows で測っていない。
    Unmeasured,
}

/// SetCooperativeLevel(`hwnd`, `flags`) の答え (取得している装置は別に断る)。
///
/// # 契約
/// - 拒む: DISCL_EXCLUSIVE と DISCL_FOREGROUND の組は `Unmeasured`
/// - 後: 排他の二つの旗のちょうど一つと、前面の二つの旗のちょうど一つと、DISCL_NOWINKEY の有無だけでなければ DIERR_INVALIDPARAM。DISCL_NONEXCLUSIVE | DISCL_BACKGROUND の他の NULL のウィンドウは E_HANDLE。DISCL_BACKGROUND と DISCL_EXCLUSIVE か DISCL_NOWINKEY の組は E_NOTIMPL。他はその協調レベルで、DISCL_NOWINKEY は装置の状態にもウィンドウに届くキーにも出ない (止めるのはシェルのキーで、ゲストから見えない) @test(sake::guests dinputlevel::the_default_host_matches_windows) @kani(dinput_cooperative_level)
pub(crate) const fn level(hwnd: Hwnd, flags: u32) -> LevelAnswer {
    if flags & !(EXCLUSIVE | NONEXCLUSIVE | FOREGROUND | BACKGROUND | NOWINKEY) != 0 {
        return LevelAnswer::Fail(DIERR_INVALIDPARAM);
    }
    match (flags & (EXCLUSIVE | NONEXCLUSIVE), flags & (FOREGROUND | BACKGROUND)) {
        (NONEXCLUSIVE, BACKGROUND) if flags & NOWINKEY == 0 => LevelAnswer::Set(Level::Background),
        (NONEXCLUSIVE, BACKGROUND) => LevelAnswer::Fail(DIERR_UNSUPPORTED),
        (EXCLUSIVE | NONEXCLUSIVE, FOREGROUND | BACKGROUND) if hwnd.0 == 0 => LevelAnswer::Fail(E_HANDLE),
        (NONEXCLUSIVE, FOREGROUND) => LevelAnswer::Set(Level::Foreground(hwnd)),
        (EXCLUSIVE, BACKGROUND) => LevelAnswer::Fail(DIERR_UNSUPPORTED),
        (EXCLUSIVE, FOREGROUND) => LevelAnswer::Unmeasured,
        _ => LevelAnswer::Fail(DIERR_INVALIDPARAM),
    }
}
