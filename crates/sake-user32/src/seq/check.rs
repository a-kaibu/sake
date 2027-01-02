//! 送るメッセージ一つと、戻りで確かめること。

use sake_gdi32::Hgdi;
use sake_save::Save;
pub use sake_user32_core::answered::Expect;

use super::outgoing::Words;
use super::param::Param;
use crate::Hwnd;
use crate::control::OwnControl;
use crate::sent::Sender;

/// 結果の確かめ方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Check {
    /// 結果を使わない。
    Nothing,
    /// 結果を使わず、スレッドの最後のエラーを ERROR_SUCCESS にする (Windows 実機で手続きの後で 0 になるもの)。
    Succeed,
    /// WM_ERASEBKGND の結果: 消去の求めを済ませ、0 なら「背景を消していない」を立てる
    /// (次の BeginPaint の fErase。Windows 実機 guest/gui.golden)。
    Erase(Hwnd),
    /// WM_NCPAINT の後: フォーカスを移したときの最後のエラーを 0 に戻す ([`Step::FocusBeforePaint`])。
    FramePainted(Hwnd),
    /// 戻り値に求めること。違う答えは扱わない。
    Expect(Expect),
    /// WM_GETMINMAXINFO の答えの追う大きさの範囲に、移す先の長方形を収める。
    Track(Hwnd),
    /// 一覧の項目の高さの答えを覚える ([`crate::derived::list::measured`])。
    Measured(Hwnd),
    /// WM_NCCALCSIZE の答え: 移す先の長方形をウィンドウの長方形に、答えの長方形をクライアントにする。初めて見せるときの
    /// WM_SIZE と WM_MOVE ([`crate::Window::size_pending`]) は、動かしても枠を変えても送っていないまま (Windows 実機
    /// guest/showmoved.golden・guest/setmenu.golden)。
    CalcSize(Hwnd),
    /// 見えるウィンドウの大きさを変える WM_NCCALCSIZE の答え: [`Check::CalcSize`] と同じ長方形にし、描いてある画素を残して描き直す
    /// 領域を覚える ([`crate::reshape::resize`])。
    Resize(Hwnd),
    /// コントロールの色の問い: 答えのブラシと DC の色で、コントロールの部分を描く。
    Control {
        /// コントロール。
        control: Hwnd,
        /// 描く部分。
        part: crate::control::paint::Part,
    },
    /// WM_CTLCOLORBTN・WM_CTLCOLORSTATIC の、システムのクラスの手続きを受け継いだコントロールの答え ([`crate::derived::paint::colored`])。
    Colored {
        /// コントロール。
        hwnd: Hwnd,
        /// 渡した DC。
        dc: Hgdi,
    },
    /// 答えを、次の [`Step::Dialog`] か [`Step::List`] へ渡す。
    Answer,
    /// NMLVDISPINFO の戻った pszText を、次の [`Step::List`] へ渡す。
    ListText(u32, bool),
    /// WM_GETMINMAXINFO の答えが、送った既定のままであることを確かめる (最大化の長さと位置を替える手続きは測っていない)。
    DefaultMinMax(Hwnd),
    /// WM_CTLCOLORDLG の答えのブラシで、ウィンドウのクライアントの全体を DC `dc` に塗る (自分のクラスのダイアログの WM_ERASEBKGND)。
    Fill {
        /// ウィンドウ。
        hwnd: Hwnd,
        /// WM_ERASEBKGND の DC。
        dc: u32,
    },
    /// 隠れたウィンドウを動かす SetWindowPos・MoveWindow の WM_WINDOWPOSCHANGING の後: 手続きが WINDOWPOS の旗に足した
    /// SWP_NOMOVE・SWP_NOSIZE に従って残りの段を決める ([`crate::place::requested`])。
    Requested(Hwnd),
    /// ウィンドウのメニューの行の WM_UAHINITMENU の答え: 既定の処理の答えでなければ扱わない ([`crate::menu::init::check_init`])。
    MenuInit(Hwnd),
    /// 親へ送った WM_SETCURSOR。親が 0 でなく答えれば残りの段を止めて TRUE (guest/rebarshow.golden の plain cursor)。
    ParentHandles,
    /// 題名の欄のための WM_GETICON: 0 なら次の種類を尋ねる ([`crate::caption::answered`])。
    Icon {
        /// ウィンドウ。
        hwnd: Hwnd,
        /// 尋ねた種類。
        kind: crate::caption::Kind,
    },
    /// 別のスレッドから送られたメッセージ: 手続きの戻り値を送り手へ答える ([`crate::sent`])。
    Reply(kome::ThreadId),
    /// 別のスレッドから SendNotifyMessageA で送られたメッセージ: 手続きの間だけ送られた最中にし、答えは返さない ([`crate::sent`])。
    Notify,
    /// [`Check::Requested`] の、EndDeferWindowPos のもの: WM_WINDOWPOSCHANGED は束の列の終わりに回す。
    Batched(Hwnd),
    /// [`Check::CalcSize`] の、EndDeferWindowPos のもの: 移さずに、次の [`Step::Postpone`] に渡す。
    BatchCalc(Hwnd),
}

/// 送るメッセージ一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Send {
    /// 宛先。
    pub hwnd: Hwnd,
    /// 番号。
    pub message: u32,
    /// 引数。
    pub wparam: Param,
    /// 引数。
    pub lparam: Param,
    /// 結果の確かめ方。
    pub check: Check,
}

impl Send {
    /// 値の引数で、結果を使わない。
    ///
    /// # 契約
    /// - 後: 値の引数で、結果を確かめない送る段 @test(the_window_scenario_translated_matches_windows)
    #[must_use]
    pub const fn values(hwnd: Hwnd, Words { message, wparam, lparam }: Words) -> Send {
        Send { hwnd, message, wparam: Param::Value(wparam), lparam: Param::Value(lparam), check: Check::Nothing }
    }

    /// 手続きが ControlProc のままのコントロールへ、値の引数で、結果を使わない。
    ///
    /// # 契約
    /// - 後: 値の引数で、結果を確かめない送る段 (受けるのは ControlProc) @test(sake::guests dialog::the_default_host_matches_windows)
    #[must_use]
    pub const fn control(control: OwnControl, Words { message, wparam, lparam }: Words) -> Send {
        Send { hwnd: control.hwnd(), message, wparam: Param::Value(wparam), lparam: Param::Value(lparam), check: Check::Nothing }
    }
}

impl Check {
    /// 段の戻り値を待つ送り手 (別のスレッドから送られたメッセージ)。
    ///
    /// # 契約
    /// - 拒む: 送り手の無い、自分の列の段なら `None`
    /// - 後: 答えを待つ送り手か、待たない送り手の印 @test(sake::guests otherwin::the_default_host_matches_windows)
    pub(super) const fn sender(self) -> Option<Sender> {
        match self {
            Check::Reply(sender) => Some(Sender::Waiting(sender)),
            Check::Notify => Some(Sender::Notify),
            Check::Nothing
            | Check::Succeed
            | Check::Answer
            | Check::ListText(..)
            | Check::Erase(_)
            | Check::FramePainted(_)
            | Check::Expect(_)
            | Check::Requested(_)
            | Check::Batched(_)
            | Check::BatchCalc(_)
            | Check::Track(_)
            | Check::DefaultMinMax(_)
            | Check::CalcSize(_)
            | Check::Resize(_)
            | Check::Control { .. }
            | Check::Fill { .. }
            | Check::ParentHandles
            | Check::MenuInit(_)
            | Check::Icon { .. }
            | Check::Colored { .. }
            | Check::Measured(_) => None,
        }
    }
}
