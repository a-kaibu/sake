//! 取り出す入力の判断: 当たりの後ですること、二度押し、最後のエラー。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_raster::geom::Point;

use crate::bits::{Pair, Times};
use crate::fixed::DOUBLE_CLICK_TIME;
use crate::hit::answer::{Fate, Hit};
use crate::input::{Click, Kind};
use sake_host::Button;
use crate::wm::WM_CHAR;
use crate::message::{Msg, TickCount};
use crate::retrieving::Taken;
use sake_winapi::args::Hwnd;

/// RegisterWindowMessage の返す番号の最も小さいもの。
const FIRST_REGISTERED: u32 = 0xC000;
/// RegisterWindowMessage の返す番号の最も大きいもの。
const LAST_REGISTERED: u32 = 0xFFFF;
/// 二度押しの範囲の半分 (SM_CXDOUBLECLK・SM_CYDOUBLECLK の既定 4 の半分)。
const DOUBLE_CLICK_HALF: i32 = 2;
/// CS_DBLCLKS。
const CS_DBLCLKS: u32 = 0x0008;

/// メッセージ `message` を渡した後で、最後のエラーを 0 にするか。
///
/// Windows 実機 (guest/charmsg.golden・guest/takeerr.golden): 四つの関数の
/// どれも、WM_CHAR か、RegisterWindowMessage の番号のメッセージを取り除いたときだけ 0 にし、残して見たときと他のメッセージでは変えない
/// (ウィンドウの文字種も、ウィンドウ宛てかスレッド宛てかも関わらない)。
///
/// # 契約
/// - 後: 取り除いた WM_CHAR か登録したメッセージなら真 @kani(user_removed_char) @test(sake::guests charmsg::the_default_host_matches_windows) @test(sake::guests takeerr::the_default_host_matches_windows)
#[must_use]
pub const fn clears_error(message: u32, taken: Taken) -> bool {
    matches!(taken, Taken::Removed) && matches!(message, WM_CHAR | FIRST_REGISTERED..=LAST_REGISTERED)
}

/// WM_MOUSEACTIVATE と WM_SETCURSOR の lParam: 下位は当たり、上位はマウスのメッセージ。
///
/// # 契約
/// - 後: 当たりの番号の下位 16 ビットと、メッセージの番号 @test(the_low_word_is_the_hit_and_the_high_word_the_message)
#[must_use]
pub const fn pointed(message: &Msg, hit: Hit) -> u32 {
    Pair { high: message.message, low: hit.code() }.value()
}

/// 当たりを確かめた入力の宛先が、活性のウィンドウか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// 活性のウィンドウそのもの。
    Active,
    /// 他のウィンドウ (活性のウィンドウの子も)。
    Other,
}

/// 当たりの戻りで見るもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Looked {
    /// 入力の種類。
    pub kind: Kind,
    /// WM_NCHITTEST の答え。
    pub hit: Hit,
    /// 取り出し方。
    pub taken: Taken,
    /// 宛先。
    pub target: Target,
}

/// WM_SETCURSOR の前にすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Before {
    /// 活性化を問う (WM_PARENTNOTIFY と WM_MOUSEACTIVATE)。
    Activate,
    /// 最後のエラーを 0 にする (ボタンのメッセージ。guest/dlgspy.golden の window.down)。
    ClearError,
    /// 何もしない。
    Nothing,
}

/// 当たりを確かめた後ですること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AfterHit {
    /// 取り出しを終える。
    Finish,
    /// 列に残したまま、二度押しを見て渡す。
    Peek,
    /// WM_SETCURSOR を送る。
    Cursor(Before),
}

/// 当たりを確かめない種類の入力の当たりが戻った。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unasked;

/// 当たりを確かめた後ですること。
///
/// 活性のウィンドウの子の上で押すと、活性化を問う (活性のウィンドウそのものでは問わない: guest/nchit.golden)。
///
/// # 契約
/// - 拒む: 離れたことと生の入力は [`Unasked`] (取り除くホイールは終える)
/// - 後: 残して見るなら、捨てる当たりは終え、他は渡す。取り除くなら、ホイールと WM_SETCURSOR を送らない当たりは終え、他はカーソルを決める @kani(user_after_hit)
pub const fn after_hit(looked: Looked) -> Result<AfterHit, Unasked> {
    let Looked { kind, hit, taken, target } = looked;
    match (kind, taken) {
        (Kind::Wheel { .. }, Taken::Removed) => Ok(AfterHit::Finish),
        // 条件は腕の中で判定する (同じ種類を条件の有無で二度分けると Flux が内部の誤りで止まる、docs/flux.md)。
        (Kind::Key { .. } | Kind::Mouse { .. } | Kind::Wheel { .. }, Taken::Left) => match hit.fate(matches!(kind, Kind::Wheel { .. })) {
            Fate::Discard => Ok(AfterHit::Finish),
            Fate::Deliver => Ok(AfterHit::Peek),
        },
        (Kind::Leave | Kind::Raw(_), Taken::Left | Taken::Removed) => Err(Unasked),
        (Kind::Key { .. } | Kind::Mouse { .. }, Taken::Removed) => Ok(if hit.sets_cursor() { AfterHit::Cursor(before_cursor(kind, target)) } else { AfterHit::Finish }),
    }
}

const fn before_cursor(kind: Kind, target: Target) -> Before {
    match (kind, target) {
        (Kind::Mouse { button: Some((_, true)), .. }, Target::Other) => Before::Activate,
        (Kind::Mouse { button: Some(_), .. }, Target::Active | Target::Other) => Before::ClearError,
        (Kind::Key { .. } | Kind::Mouse { button: None, .. } | Kind::Wheel { .. } | Kind::Leave | Kind::Raw(_), Target::Active | Target::Other) => Before::Nothing,
    }
}

/// 押したボタン。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pressed {
    /// ボタン。
    pub button: Button,
    /// 宛先のウィンドウ。
    pub hwnd: Hwnd,
    /// 時刻。
    pub time: TickCount,
    /// 位置 (画面の座標)。
    pub pt: Point<i32>,
}

/// 二度押しを受けるかを決めるもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Receiver {
    /// クラスの様式。
    pub class_style: u32,
    /// システムの Button か (二度押しを受けるクラス。guest/dlgspy.golden の check.double・ok.double)。
    pub button_control: bool,
    /// メニューの追跡の輪の中か (クラスによらず受ける。guest/menubar.golden の bar.reclick)。
    pub tracking_menu: bool,
}

/// 時刻 `first` の押しの後の、時刻 `second` の押しが、二度押しと数える時間のうちか (時刻は 32 ビットで回る)。
///
/// # 契約
/// - 後: 間が [`DOUBLE_CLICK_TIME`] 以下なら真 @kani(user_double_click_time)
#[must_use]
pub const fn within_double_click(times: Times) -> bool {
    times.within(DOUBLE_CLICK_TIME)
}

const fn near(before: i32, after: i32) -> bool {
    before.saturating_sub(DOUBLE_CLICK_HALF) <= after && after < before.saturating_add(DOUBLE_CLICK_HALF)
}

/// 押し `now` が、前の押し `prior` に続く二度押しか。
///
/// # 契約
/// - 後: 同じボタンと同じウィンドウで、500 ミリ秒以内、前の位置を中心とする 4×4 の中で、受ける相手 (クライアントの外はいつも) なら真 @test(a_double_click_is_a_second_press_near_in_time_and_space)
#[must_use]
pub fn doubles(prior: Click, now: Pressed, hit: Hit, receiver: Receiver) -> bool {
    let quick = within_double_click(Times { first: prior.time.get(), second: now.time.get() });
    let same = prior.button == now.button && prior.hwnd == now.hwnd && near(prior.pt.x, now.pt.x) && near(prior.pt.y, now.pt.y);
    let accepts = match hit {
        Hit::Client | Hit::Transparent => receiver.button_control || receiver.class_style & CS_DBLCLKS != 0 || receiver.tracking_menu,
        Hit::Outside(_) => true,
    };
    accepts && quick && same
}
