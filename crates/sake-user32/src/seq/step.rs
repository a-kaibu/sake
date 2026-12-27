//! メッセージの列の段と、送り終えたときの続き。

use super::Words;
use sake_save::Save;
use super::{Effect, Send};
use sake_gdi32::Hgdi;
use sake::win::args::Hwnd;
use crate::retrieve::Retrieve;

/// 列の段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Step {
    /// メッセージを送る。
    #[save(1)]
    Send(#[save(1)] Send),
    /// そのスレッドのフォーカスを `Hwnd` へ移す (既にあれば何もしない)。
    #[save(2)]
    Focus(#[save(1)] Hwnd),
    /// `Hwnd` が活性のままで、そのスレッドにフォーカスが無ければ、フォーカスを移す
    /// (WM_ACTIVATE の手続きが移さなかった場合)。
    #[save(3)]
    FocusIfNone(#[save(1)] Hwnd),
    /// [`Step::Focus`] の、WM_ACTIVATE の既定の処理のもの: 入力文脈を外したウィンドウの最後のエラーを残す (0 に戻すのは、活性化の列の
    /// 後の段。guest/fullwin.golden の show)。
    #[save(4)]
    FocusActivated(#[save(1)] Hwnd),
    /// [`Step::FocusIfNone`] の、次に WM_NCPAINT で枠を描く列のもの。`Hwnd` が imm32 で入力文脈を外したウィンドウなら、フォーカスを
    /// 移して ERROR_INVALID_HANDLE になった最後のエラーを、[`Step::FocusIfNone`] はすぐ 0 に戻し (guest/showpopcap.golden・
    /// swpmove.golden)、こちらは残す。0 に戻すのは枠を描き終えた後の [`super::Check::FramePainted`] (guest/fullwin.golden の show:
    /// WM_NCPAINT に入ったときは 6)。
    #[save(5)]
    FocusBeforePaint(#[save(1)] Hwnd),
    /// そのスレッドのフォーカスを外す。
    #[save(6)]
    Unfocus,
    /// そのスレッドのフォーカスを、WM_KILLFOCUS を送らずに外す (WM_IME_SETCONTEXT (0) だけを送る。Windows 実機
    /// guest/showframed.golden: 前面でない活性のウィンドウを壊すとき)。
    #[save(7)]
    DropFocus,
    /// 前の WM_SETICON からまだなら、題名の欄のアイコンを尋ねる ([`crate::caption::ask_icons`])。
    #[save(8)]
    AskIcons(#[save(1)] Hwnd),
    /// プロセスで最初に題名の欄を用意するなら、最後のエラーを 0 にする ([`crate::caption::load_caption`])。
    #[save(9)]
    LoadCaption,
    /// 見えるウィンドウを、覚えた移す先へ大きさを変えずに運び、要れば枠と背景を描き直す ([`crate::reshape::carry_shown`])。
    #[save(10)]
    CarryShown(#[save(1)] Hwnd),
    /// WM_NCCALCSIZE の答えがクライアントを `client` から変えていれば扱わない ([`crate::place::reframe::same_client`])。
    #[save(11)]
    SameClient {
        /// ウィンドウ。
        #[save(1)]
        hwnd: Hwnd,
        /// 枠を変える前のクライアントの長方形 (画面の座標)。
        #[save(2)]
        client: crate::Rect,
    },
    /// コントロールが見えていれば、全体をその場で描き直す。
    #[save(12)]
    Repaint(#[save(1)] Hwnd),
    /// ウィンドウが見えていて更新の領域があれば、WM_PAINT を送る。
    #[save(13)]
    Paint(#[save(1)] Hwnd),
    /// WM_PAINT の手続きが戻ったウィンドウに消去が残っていれば、WM_ERASEBKGND を送る ([`crate::paint::erase_step`])。
    #[save(14)]
    Painted(#[save(1)] Hwnd),
    /// 親が描くボタンの DC を作り、親へ WM_CTLCOLORBTN と WM_DRAWITEM を送る ([`crate::control::owner_steps`])。
    #[save(30)]
    Owner {
        /// ボタン。
        #[save(1)]
        hwnd: Hwnd,
        /// ODA_*。
        #[save(2)]
        action: u32,
        /// 更新の領域にだけ描くか。
        #[save(3)]
        update: bool,
    },
    /// システムのクラスの手続きを受け継いだコントロールを描く列の、メッセージの間の段 ([`crate::derived::paint::advance`])。
    #[save(15)]
    Derived {
        /// コントロール。
        #[save(1)]
        hwnd: Hwnd,
        /// 描く DC。
        #[save(2)]
        dc: Hgdi,
        /// 段。
        #[save(3)]
        stage: crate::derived::paint::Stage,
    },
    /// アクセラレータの、WM_INITMENU の後の段 ([`crate::accel::stage_steps`])。
    #[save(16)]
    Accelerate(#[save(1)] crate::accel::Route, #[save(2)] crate::accel::Stage),
    /// IsDialogMessageA の続き: 前に送ったメッセージの答えを見て、次の段を決める ([`crate::dialog::navigate`])。
    #[save(17)]
    Dialog {
        /// 決めること。
        #[save(1)]
        act: crate::dialog::navigate::Act,
        /// 前の [`super::Check::Answer`] の答え (宛先が無ければ 0)。
        #[save(2)]
        answer: u32,
    },
    /// 状態を変える。
    #[save(18)]
    Effect(#[save(1)] Effect),
    /// コントロールの、親に色を問わない部分を描く ([`crate::control::paint::quiet`])。
    #[save(19)]
    Quiet(#[save(1)] Hwnd),
    /// 一覧の続き: 前に送った知らせの答えを見て、次の段を決める ([`crate::inherited::listview::act`])。
    #[save(26)]
    List {
        /// 一覧。
        #[save(1)]
        list: Hwnd,
        /// 行うこと。
        #[save(2)]
        act: crate::inherited::listview::Act,
        /// 前の知らせの答え (LVN_GETDISPINFO は文字の番地)。
        #[save(3)]
        answer: u32,
    },
    /// タブの続き: 前に送った知らせの答えを見て、次の段を決める ([`crate::inherited::tab::input::act`])。
    #[save(29)]
    Tab {
        /// タブ。
        #[save(1)]
        tab: Hwnd,
        /// 行うこと。
        #[save(2)]
        act: crate::inherited::tab::input::Act,
        /// 前の知らせの答え。
        #[save(3)]
        answer: u32,
    },
    /// 列の結果をこの値にする。
    #[save(27)]
    Finish(#[save(1)] u32),
    /// そのスレッドの最後のエラーを ERROR_SUCCESS にする (Windows 実機で列の途中で 0 になるところ)。
    #[save(20)]
    Succeed,
    /// 全画面の装置が様式を替えたウィンドウの枠を作り直す ([`crate::display::fullscreen::reframe_steps`])。
    #[save(25)]
    Reframe(#[save(1)] Hwnd),
    /// そのスレッドの最後のエラーをこの値にする (Windows 実機で列の途中で失敗の値になるところ)。
    #[save(21)]
    Error(#[save(1)] sake::win::error::WinError),
    /// EndDeferWindowPos の一つのウィンドウを置く段 ([`crate::defer::arrange`])。
    #[save(22)]
    Deferred(#[save(1)] crate::defer::Deferred),
    /// EndDeferWindowPos の一つのウィンドウの変更を、全てのウィンドウに尋ね終える列の終わりに回す。
    #[save(23)]
    Postpone(#[save(1)] crate::defer::Commit),
    /// 回した変更を行い、WM_WINDOWPOSCHANGED の WINDOWPOS を決めて列の終わりに回す ([`crate::defer::commit`])。
    #[save(24)]
    Commit(#[save(1)] crate::defer::Commit),
    /// ShowWindowAsync の見せる・隠す: 取り出すときの様子で [`crate::input::quiet`] の列に展開する。
    #[save(28)]
    ShowAsync {
        /// ウィンドウ。
        #[save(1)]
        hwnd: Hwnd,
        /// ShowWindow の指定 (SW_)。
        #[save(2)]
        command: u32,
    },
}

impl Step {
    /// `hwnd` へ値の引数で送り、答えを使わない段。
    ///
    /// # 契約
    /// - 後: 値の引数の送る段 @test(sake::guests dlgspy::the_default_host_matches_windows)
    #[must_use]
    pub const fn tell(hwnd: Hwnd, words: Words) -> Step {
        Step::Send(Send::values(hwnd, words))
    }
}

/// 送り終えたときの続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Done {
    /// この値を関数の結果にする。
    #[save(1)]
    Value(#[save(1)] u32),
    /// メッセージを取り出し直す。
    #[save(2)]
    Retrieve(#[save(1)] Retrieve),
    /// ウィンドウの破棄を続ける。
    #[save(3)]
    Destroy(#[save(1)] Box<crate::Destruction>),
    /// 祖先を活性にした後、フォーカスを `Hwnd` へ移し、前のフォーカスを SetFocus の結果にする。
    #[save(4)]
    Refocus(#[save(1)] Hwnd),
    /// BeginPaint を終える (PAINTSTRUCT を書いて DC を返す)。
    #[save(5)]
    BeginPaint(#[save(1)] crate::paint::Painting),
    /// メニューの行を並べ、WM_NCCALCSIZE の長方形を書く。
    #[save(6)]
    MenuBar(#[save(1)] crate::menu::Placing),
    /// 持ち主を止め終えたダイアログ ([`crate::User::openings`] の最後) を作る。
    #[save(7)]
    OpenDialog,
    /// 見せ終えたモーダルのダイアログのメッセージの輪を始める。
    #[save(8)]
    ModalBegin(#[save(1)] Hwnd),
    /// モーダルのダイアログのメッセージの輪を続ける。
    #[save(9)]
    Modal(#[save(1)] Hwnd),
    /// 取り出した WM_DWMNCRENDERINGCHANGED (0) の枠を変え終えて、手続きへ送る。
    #[save(10)]
    RenderingLost {
        /// 宛先。
        #[save(1)]
        hwnd: Hwnd,
        /// 送り手。
        #[save(2)]
        caller: crate::msg::Dispatcher,
    },
    /// GetMenuItemRect の忘れた行を並べ直し、長方形を書く。
    #[save(11)]
    MenuRect(#[save(1)] crate::menu::rect::Relaying),
    /// 活性にしたモードレスのダイアログの最初の WS_TABSTOP の子へフォーカスを移し、(テンプレートが見えるものなら) 見せて返す。
    #[save(12)]
    DialogFocus {
        /// ダイアログ。
        #[save(1)]
        hwnd: Hwnd,
        /// テンプレートに WS_VISIBLE があるか。
        #[save(2, absent = false)]
        visible: bool,
    },
    /// 活性を受けたモーダルのダイアログを見せる。
    #[save(13)]
    DialogShow(#[save(1)] Hwnd),
    /// 開いたメニューの追跡を続ける ([`crate::menu::tracking::advance`])。
    #[save(14)]
    Menu,
    /// ボタンが離れるのを待つ一覧の取り出しへ進む ([`crate::inherited::listview::awaiting`])。
    #[save(16)]
    Press(#[save(1)] Hwnd),
    /// この LONG を符号で LONG_PTR に伸ばして結果にする (SetWindowLongPtr が返す前の様式)。
    #[save(15)]
    LongPtr(#[save(1)] u32),
    /// ダイアログのゲストのクラスの項目の子を作り終えた。
    #[save(17)]
    DialogItem(#[save(1)] Hwnd),
}
