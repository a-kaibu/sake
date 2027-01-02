//! メッセージの列の段と、送り終えたときの続き。

use super::Words;
use sake_save::Save;
use kome::ThreadId;
use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::state;
use crate::User;
use super::{Effect, Send};
use sake_gdi32::Hgdi;
use sake::win::args::Hwnd;
use crate::retrieve::Retrieve;

/// 列の段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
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
    /// 前の WM_SETICON からまだなら、題名の欄のアイコンを尋ねる ([`crate::caption::ask_icons`])。
    AskIcons(Hwnd),
    /// プロセスで最初に題名の欄を用意するなら、最後のエラーを 0 にする ([`crate::caption::load_caption`])。
    LoadCaption,
    /// 見えるウィンドウを、覚えた移す先へ大きさを変えずに運び、要れば枠と背景を描き直す ([`crate::reshape::carry_shown`])。
    CarryShown(Hwnd),
    /// WM_NCCALCSIZE の答えがクライアントを `client` から変えていれば扱わない ([`crate::place::reframe::same_client`])。
    SameClient {
        /// ウィンドウ。
        hwnd: Hwnd,
        /// 枠を変える前のクライアントの長方形 (画面の座標)。
        client: crate::Rect,
    },
    /// コントロールが見えていれば、全体をその場で描き直す。
    Repaint(Hwnd),
    /// ウィンドウが見えていて更新の領域があれば、WM_PAINT を送る。
    Paint(Hwnd),
    /// WM_PAINT の手続きが戻ったウィンドウに消去が残っていれば、WM_ERASEBKGND を送る ([`crate::paint::erase_step`])。
    Painted(Hwnd),
    /// 親が描くボタンの DC を作り、親へ WM_CTLCOLORBTN と WM_DRAWITEM を送る ([`crate::control::owner_steps`])。
    Owner {
        /// ボタン。
        hwnd: Hwnd,
        /// ODA_*。
        action: u32,
        /// 更新の領域にだけ描くか。
        update: bool,
    },
    /// システムのクラスの手続きを受け継いだコントロールを描く列の、メッセージの間の段 ([`crate::derived::paint::advance`])。
    Derived {
        /// コントロール。
        hwnd: Hwnd,
        /// 描く DC。
        dc: Hgdi,
        /// 段。
        stage: crate::derived::paint::Stage,
    },
    /// アクセラレータの、WM_INITMENU の後の段 ([`crate::accel::stage_steps`])。
    Accelerate(crate::accel::Route, crate::accel::Stage),
    /// IsDialogMessage の続き: 前に送ったメッセージの答えを見て、次の段を決める ([`sake_user32_core::dialog::navigate`])。
    Dialog {
        /// 決めること。
        act: crate::dialog::message::Keyed,
        /// 前の [`super::Check::Answer`] の答え (宛先が無ければ 0)。
        answer: u32,
    },
    /// タブの絵の `from` 番目からを描く。像の前で ImageList_DrawEx を呼び、戻ったら続きを描く ([`crate::inherited::tab::segment`])。
    TabDraw {
        /// タブ。
        hwnd: Hwnd,
        /// 描く DC。
        dc: Hgdi,
        /// 描く絵の番号。
        from: u32,
    },
    /// 状態を変える。
    Effect(Effect),
    /// コントロールの、親に色を問わない部分を描く ([`crate::control::paint::quiet`])。
    Quiet(Hwnd),
    /// 一覧の続き: 前に送った知らせの答えを見て、次の段を決める ([`crate::inherited::listview::act`])。
    List {
        /// 一覧。
        list: Hwnd,
        /// 行うこと。
        act: crate::inherited::listview::Act,
        /// 前の知らせの答え (LVN_GETDISPINFO は文字の番地)。
        answer: u32,
    },
    /// タブの続き: 前に送った知らせの答えを見て、次の段を決める ([`crate::inherited::tab::input::act`])。
    Tab {
        /// タブ。
        tab: Hwnd,
        /// 行うこと。
        act: crate::inherited::tab::input::Act,
        /// 前の知らせの答え。
        answer: u32,
    },
    /// 一覧の項目の像を comctl32 の ImageList_Draw で描く。
    Image(Picture),
    /// 列の結果をこの値にする。
    Finish(u32),
    /// そのスレッドの最後のエラーを ERROR_SUCCESS にする (Windows 実機で列の途中で 0 になるところ)。
    Succeed,
    /// 全画面の装置が様式を替えたウィンドウの枠を作り直す ([`crate::display::fullscreen::reframe_steps`])。
    Reframe(Hwnd),
    /// そのスレッドの最後のエラーをこの値にする (Windows 実機で列の途中で失敗の値になるところ)。
    Error(sake::win::error::WinError),
    /// EndDeferWindowPos の一つのウィンドウを置く段 ([`crate::defer::arrange`])。
    Deferred(crate::defer::Deferred),
    /// EndDeferWindowPos の一つのウィンドウの変更を、全てのウィンドウに尋ね終える列の終わりに回す。
    Postpone(crate::defer::Commit),
    /// 回した変更を行い、WM_WINDOWPOSCHANGED の WINDOWPOS を決めて列の終わりに回す ([`crate::defer::commit`])。
    Commit(crate::defer::Commit),
    /// ShowWindowAsync の見せる・隠す: 取り出すときの様子で [`crate::input::quiet`] の列に展開する。
    ShowAsync {
        /// ウィンドウ。
        hwnd: Hwnd,
        /// ShowWindow の指定 (SW_)。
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

/// ウィンドウの DC に描く像リストの一つの像。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Picture {
    /// ウィンドウ。
    pub window: Hwnd,
    /// 像のリスト。
    pub images: u32,
    /// 像の番号。
    pub index: u32,
    /// 左上の横の位置。
    pub x: i32,
    /// 左上の縦の位置。
    pub y: i32,
    /// 選んだ項目の色と混ぜて描くか (ILD_SELECTED)。
    pub selected: bool,
}

/// 送り終えたときの続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Done {
    /// この値を関数の結果にする。
    Value(u32),
    /// メッセージを取り出し直す。
    Retrieve(Retrieve),
    /// ウィンドウの破棄を続ける。
    Destroy(Box<crate::Destruction>),
    /// 祖先を活性にした後、フォーカスを `Hwnd` へ移し、前のフォーカスを SetFocus の結果にする。
    Refocus(Hwnd),
    /// BeginPaint を終える (PAINTSTRUCT を書いて DC を返す)。
    BeginPaint(crate::paint::Painting),
    /// メニューの行を並べ、WM_NCCALCSIZE の長方形を書く。
    MenuBar(crate::menu::Placing),
    /// 持ち主を止め終えたダイアログ ([`crate::User::openings`] の最後) を作る。
    OpenDialog,
    /// 見せ終えたモーダルのダイアログのメッセージの輪を始める。
    ModalBegin(Hwnd),
    /// モーダルのダイアログのメッセージの輪を続ける。
    Modal(Hwnd),
    /// 取り出した WM_DWMNCRENDERINGCHANGED (0) の枠を変え終えて、手続きへ送る。
    RenderingLost {
        /// メッセージの wParam。
        wparam: u32,
        /// 宛先。
        hwnd: Hwnd,
        /// 送り手。
        caller: crate::msg::Dispatcher,
    },
    /// GetMenuItemRect の忘れた行を並べ直し、長方形を書く。
    MenuRect(crate::menu::rect::Relaying),
    /// 活性にしたモードレスのダイアログの最初の WS_TABSTOP の子へフォーカスを移し、(テンプレートが見えるものなら) 見せて返す。
    DialogFocus {
        /// ダイアログ。
        hwnd: Hwnd,
        /// テンプレートに WS_VISIBLE があるか。
        visible: bool,
        /// どこから活性を受けたか。
        woken: sake_user32_core::dialog::show::Woken,
    },
    /// 活性を受けたモーダルのダイアログを見せる。
    DialogShow(Hwnd),
    /// 開いたメニューの追跡を続ける ([`crate::menu::tracking::advance`])。
    Menu,
    /// ボタンが離れるのを待つ一覧の取り出しへ進む ([`crate::inherited::listview::awaiting`])。
    Press(Hwnd),
    /// この LONG を符号で LONG_PTR に伸ばして結果にする (SetWindowLongPtr が返す前の様式)。
    LongPtr(u32),
    /// ダイアログのゲストのクラスの項目の子を作り終えた。
    DialogItem(Hwnd),
}

/// 進めている列の次の段の前に `step` を置く。
///
/// # 契約
/// - 拒む: 列が無ければ `End`
/// - 後: 次に処理する段は `step` @test(sake::guests tabicon::the_default_host_matches_windows)
pub(crate) fn again(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, step: Step) -> Result<(), End> {
    let sequence = ctx.dll_mut().sequences.get_mut(&thread).and_then(|stack| stack.last_mut()).ok_or(state("送っている列が無い"))?;
    sequence.steps.push_front(step);
    Ok(())
}
