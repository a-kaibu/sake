//! メッセージの列の段と、送り終えたときの続き。

use super::{Effect, Send};
use crate::win::gdi32::Hgdi;
use crate::win::user32::Hwnd;
use crate::win::user32::retrieve::Retrieve;

/// 列の段。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// メッセージを送る。
    Send(Send),
    /// そのスレッドのフォーカスを `Hwnd` へ移す (既にあれば何もしない)。
    Focus(Hwnd),
    /// `Hwnd` が活性のままで、そのスレッドにフォーカスが無ければ、フォーカスを移す
    /// (WM_ACTIVATE の手続きが移さなかった場合)。
    FocusIfNone(Hwnd),
    /// [`Step::Focus`] の、WM_ACTIVATE の既定の処理のもの: 入力文脈を外したウィンドウの最後のエラーを残す (0 に戻すのは、活性化の列の
    /// 後の段。guest/fullwin.golden の show)。
    FocusActivated(Hwnd),
    /// [`Step::FocusIfNone`] の、次に WM_NCPAINT で枠を描く列のもの。`Hwnd` が imm32 で入力文脈を外したウィンドウなら、フォーカスを
    /// 移して ERROR_INVALID_HANDLE になった最後のエラーを、[`Step::FocusIfNone`] はすぐ 0 に戻し (guest/showpopcap.golden・
    /// swpmove.golden)、こちらは残す。0 に戻すのは枠を描き終えた後の [`super::Check::FramePainted`] (guest/fullwin.golden の show:
    /// WM_NCPAINT に入ったときは 6)。
    FocusBeforePaint(Hwnd),
    /// そのスレッドのフォーカスを外す。
    Unfocus,
    /// そのスレッドのフォーカスを、WM_KILLFOCUS を送らずに外す (WM_IME_SETCONTEXT (0) だけを送る。Windows 実機
    /// guest/showframed.golden: 前面でない活性のウィンドウを壊すとき)。
    DropFocus,
    /// 前の WM_SETICON からまだなら、題名の欄のアイコンを尋ねる ([`crate::win::user32::caption::ask_icons`])。
    AskIcons(Hwnd),
    /// プロセスで最初に題名の欄を用意するなら、最後のエラーを 0 にする ([`crate::win::user32::caption::load_caption`])。
    LoadCaption,
    /// 見えるウィンドウを、覚えた移す先へ大きさを変えずに運び、要れば枠と背景を描き直す ([`crate::win::user32::reshape::carry_shown`])。
    CarryShown(Hwnd),
    /// WM_NCCALCSIZE の答えがクライアントを `client` から変えていれば扱わない ([`crate::win::user32::place::reframe::same_client`])。
    SameClient {
        /// ウィンドウ。
        hwnd: Hwnd,
        /// 枠を変える前のクライアントの長方形 (画面の座標)。
        client: crate::win::user32::Rect,
    },
    /// コントロールが見えていれば、全体をその場で描き直す。
    Repaint(Hwnd),
    /// ウィンドウが見えていて更新の領域があれば、WM_PAINT を送る。
    Paint(Hwnd),
    /// WM_PAINT の手続きが戻ったウィンドウに消去が残っていれば、WM_ERASEBKGND を送る ([`crate::win::user32::paint::erase_step`])。
    Painted(Hwnd),
    /// システムのクラスの手続きを受け継いだコントロールを描く列の、メッセージの間の段 ([`crate::win::user32::derived::paint::advance`])。
    Derived {
        /// コントロール。
        hwnd: Hwnd,
        /// 描く DC。
        dc: Hgdi,
        /// 段。
        stage: crate::win::user32::derived::paint::Stage,
    },
    /// アクセラレータの、WM_INITMENU の後の段 ([`crate::win::user32::accel::stage_steps`])。
    Accelerate(crate::win::user32::accel::Route, crate::win::user32::accel::Stage),
    /// IsDialogMessageA の続き: 前に送ったメッセージの答えを見て、次の段を決める ([`crate::win::user32::dialog::navigate`])。
    Dialog {
        /// 決めること。
        act: crate::win::user32::dialog::navigate::Act,
        /// 前の [`super::Check::Answer`] の答え (宛先が無ければ 0)。
        answer: u32,
    },
    /// 状態を変える。
    Effect(Effect),
    /// コントロールの、親に色を問わない部分を描く ([`crate::win::user32::control::paint::quiet`])。
    Quiet(Hwnd),
    /// そのスレッドの最後のエラーを ERROR_SUCCESS にする (Windows 実機で列の途中で 0 になるところ)。
    Succeed,
    /// そのスレッドの最後のエラーをこの値にする (Windows 実機で列の途中で失敗の値になるところ)。
    Error(crate::win::error::WinError),
}

impl Step {
    /// `hwnd` へ値の引数で送り、答えを使わない段。
    ///
    /// # 契約
    /// - 後: 値の引数の送る段 @test(sake::guests dlgspy::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号と引数はどの値でも (写すだけ)
    #[must_use]
    pub const fn tell(hwnd: Hwnd, message: u32, wparam: u32, lparam: u32) -> Step {
        Step::Send(Send::values(hwnd, message, wparam, lparam))
    }
}

/// 送り終えたときの続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Done {
    /// この値を関数の結果にする。
    Value(u32),
    /// メッセージを取り出し直す。
    Retrieve(Retrieve),
    /// 隠し終えたウィンドウの破棄を続ける (WM_DESTROY を送る)。
    Destroy {
        /// ウィンドウ。
        hwnd: Hwnd,
        /// 破棄の結果。
        done: u32,
    },
    /// 壊すウィンドウの、`index` 番目からの子孫の破棄を続ける (フォーカスを親へ移した後)。
    Descendants {
        /// 壊すウィンドウ。
        hwnd: Hwnd,
        /// 次に WM_DESTROY を送る子孫。
        index: u32,
        /// 破棄の結果。
        done: u32,
    },
    /// 祖先を活性にした後、フォーカスを `Hwnd` へ移し、前のフォーカスを SetFocus の結果にする。
    Refocus(Hwnd),
    /// BeginPaint を終える (PAINTSTRUCT を書いて DC を返す)。
    BeginPaint(crate::win::user32::paint::Painting),
    /// メニューの行を並べ、WM_NCCALCSIZE の長方形を書く。
    MenuBar(crate::win::user32::menu::Placing),
    /// 持ち主を止め終えたダイアログ ([`crate::win::user32::User::openings`] の最後) を作る。
    OpenDialog,
    /// 見せ終えたモーダルのダイアログのメッセージの輪を始める。
    ModalBegin(Hwnd),
    /// モーダルのダイアログのメッセージの輪を続ける。
    Modal(Hwnd),
    /// 取り出した WM_DWMNCRENDERINGCHANGED (0) の枠を変え終えて、手続きへ送る。
    RenderingLost {
        /// 宛先。
        hwnd: Hwnd,
        /// 送り手。
        caller: crate::win::user32::msg::Dispatcher,
    },
    /// GetMenuItemRect の忘れた行を並べ直し、長方形を書く。
    MenuRect(crate::win::user32::menu::rect::Relaying),
}
