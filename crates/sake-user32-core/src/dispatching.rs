//! DispatchMessageA・DispatchMessageW が取り出したメッセージを配る先 (Windows 実機 guest/msgwide.golden・dlgstart.golden)。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// WM_TIMER。
pub const WM_TIMER: u32 = 0x0113;
/// WM_PAINT。
pub const WM_PAINT: u32 = 0x000F;
/// WM_SYSTIMER。
pub const WM_SYSTIMER: u32 = 0x0118;
/// WM_DWMNCRENDERINGCHANGED。
pub const WM_DWMNCRENDERINGCHANGED: u32 = 0x031F;
/// 点滅の WM_SYSTIMER の wParam (タイマーの番号)。
pub const BLINK_ID: u32 = 0xFFFF;
/// 点滅の WM_SYSTIMER の lParam: 点滅を行う、ゲストから呼べないカーネルの手続きの番地 (実機でも起動ごとに変わる)。
pub const BLINK_PROC: u32 = 0x8000_0118;

/// 配るメッセージの番号と引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Posted {
    /// 宛先。0 ならスレッドへのメッセージ。
    pub hwnd: u32,
    /// 番号。
    pub message: u32,
    /// 一つ目の引数の下の語。
    pub wparam: u32,
    /// 二つ目の引数の下の語。
    pub lparam: u32,
}

/// WM_TIMER の手続きが SetTimer で登録したものか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Registration {
    /// 登録してある。
    Registered,
    /// 登録していない。
    Unknown,
}

/// 宛先のウィンドウ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Destination {
    /// 表に無い。
    Missing,
    /// 呼んだスレッドのもの。
    Own,
    /// 別のスレッドのもの。
    Foreign,
}

/// 配る先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    /// TIMERPROC を呼ぶ。
    Timer {
        /// 手続き。
        proc_addr: u32,
    },
    /// キャレットを反転して 0。
    Blink,
    /// 何もせず 0。
    Nothing,
    /// 無効なウィンドウの最後のエラーで 0。
    Missing,
    /// 手続きへ送る。
    Deliver(Delivery),
}

/// 手続きへの送り方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Delivery {
    /// そのまま送る。
    Plain,
    /// WM_PAINT: 戻った後に消去を送る。
    Paint,
    /// WM_DWMNCRENDERINGCHANGED (0): 枠を変えてから送る。
    RenderingLost,
}

/// 配れない訳。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// 登録していない TIMERPROC の WM_TIMER。
    TimerWithoutProc,
    /// 別のスレッドのウィンドウへのメッセージ。
    OtherThreadWindow,
}

/// 番号と wParam と lParam が、取り出したキャレットの点滅のものか。
///
/// # 契約
/// - 後: 番号・wParam・lParam が点滅のものなら真 @kani(user_caret_blink_message)
#[must_use]
pub const fn blinks(posted: Posted) -> bool {
    posted.message == WM_SYSTIMER && posted.wparam == BLINK_ID && posted.lparam == BLINK_PROC
}

/// `posted` の配る先。`timer` は手続きのある WM_TIMER の登録、`destination` は宛先のウィンドウ。
///
/// # 契約
/// - 拒む: 手続きのある WM_TIMER で登録が無いか、点滅でなく hwnd が 0 でない別のスレッドのウィンドウなら [`Refusal`] @kani(user_dispatch_route)
/// - 後: 手続きのある WM_TIMER はそれを呼び、点滅は反転し、hwnd が 0 なら何もせず、表に無ければ無効、他は送る @test(every_case_of_a_message_has_one_route) @kani(user_dispatch_route)
pub const fn route(posted: Posted, timer: Registration, destination: Destination) -> Result<Route, Refusal> {
    if posted.message == WM_TIMER && posted.lparam != 0 {
        return match timer {
            Registration::Registered => Ok(Route::Timer { proc_addr: posted.lparam }),
            Registration::Unknown => Err(Refusal::TimerWithoutProc),
        };
    }
    if blinks(posted) {
        return Ok(Route::Blink);
    }
    if posted.hwnd == 0 {
        return Ok(Route::Nothing);
    }
    match destination {
        Destination::Missing => Ok(Route::Missing),
        Destination::Foreign => Err(Refusal::OtherThreadWindow),
        Destination::Own => Ok(Route::Deliver(delivery(posted))),
    }
}

/// 呼んだスレッドのウィンドウへの送り方。
const fn delivery(posted: Posted) -> Delivery {
    if posted.message == WM_DWMNCRENDERINGCHANGED && posted.wparam == 0 {
        Delivery::RenderingLost
    } else if posted.message == WM_PAINT {
        Delivery::Paint
    } else {
        Delivery::Plain
    }
}
