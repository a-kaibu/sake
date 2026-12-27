//! 順に送るメッセージの列: 活性化・フォーカス・表示の変化が手続きへ送るメッセージを、一つずつ
//! 送っては戻りを待ち、最後に関数の結果を返す。
//!
//! 列の段 ([`Step`]) には、メッセージを送る段のほかに、その時点の状態で中身が決まる段
//! (フォーカスを移す、外す) と、状態を変える段 ([`Effect`]) がある。同じスレッドの関数
//! (ShowWindow など) は列をその場で処理し、他から来た変化 (ホストのフォーカス、別のスレッドの
//! 活性化) は相手のスレッドの [`super::Queue::incoming`] に積まれ、そのスレッドがメッセージを
//! 取り出すときに処理される。
//!
//! Windows 実機の順 (guest/input.golden): 活性化は WM_ACTIVATEAPP・WM_NCACTIVATE・WM_ACTIVATE の
//! 後にフォーカスを移し (DefWindowProcA の WM_ACTIVATE が移す。手続きが移さなければ、戻った後に
//! 移す)、フォーカスを移すと WM_IME_SETCONTEXT・WM_SETFOCUS を、外すと WM_KILLFOCUS・
//! WM_IME_SETCONTEXT を送る。

mod coords;
mod answers;
mod effect;
mod focus;
mod outgoing;
mod place;
mod step;

pub use outgoing::Words;

pub(super) use self::coords::{needs_paint, window_bounds};
pub(super) use self::focus::{focus_after_activation, refocus, release};
pub use self::effect::{Effect, Hold};
pub use self::place::{SWP_NOCLIENTMOVE, SWP_NOCLIENTSIZE, WindowPos};
pub use self::focus::Focus;
pub use self::step::{Done, Step};
use sake_user32_core::longs::sign_extended;
use sake_save::Save;
use sake_num::{Absent, OrAbsent};
use self::focus::{drop_focus, focus, focus_if_none, settle, settled, unfocus};
pub use self::outgoing::position;
use self::outgoing::send_now;
use crate::cases::User32Case;
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use crate::User;
use std::collections::VecDeque;

use kome::ThreadId;
use super::sent::Sender;
use super::{Hwnd, input};
use super::control::OwnControl;
use sake::end::End;
use sake::win::api::unsupported;
use sake_gdi32::Hgdi;
use sake::win::{Reply, state};

/// WM_SETFOCUS。
pub const WM_SETFOCUS: u32 = 0x0007;
/// WM_KILLFOCUS。
pub const WM_KILLFOCUS: u32 = 0x0008;
/// WM_IME_NOTIFY。
pub const WM_IME_NOTIFY: u32 = 0x0282;
/// WM_IME_SETCONTEXT。
pub const WM_IME_SETCONTEXT: u32 = 0x0281;
/// WM_IME_SETCONTEXT の lParam (ISC_SHOWUIALL)。
pub const ISC_SHOWUIALL: u32 = 0xC000_000F;

/// 引数の中身。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Param {
    /// 値。
    #[save(1)]
    Value(#[save(1)] u32),
    /// WINDOWPOS (引数はスタックに置いた中身のアドレス)。手続きが中身を変えたら扱わない。
    #[save(2)]
    Pos(#[save(1)] WindowPos),
    /// 送る間だけのウィンドウの DC (描ける範囲は更新の領域、無ければクライアントの全体)。
    #[save(3)]
    Dc,
    /// 送る間だけの領域のハンドル (クライアントの一部だけを描き直す WM_NCPAINT。[`super::exposure::frame_region`] が作る)。
    #[save(4)]
    Region(#[save(1)] Hgdi),
    /// 送る間だけの、更新の領域だけに描けるウィンドウの DC (更新の領域が空ならどこにも描けない。Windows 実機 guest/formmove.golden・drawbar.golden の bar.again の後の画素)。
    #[save(5)]
    UpdateDc,
    /// 送る間だけの、覚えた枠の描き直しの領域 ([`super::User::exposed`]) の HRGN (見えるまま動かしたウィンドウの WM_NCPAINT)。
    #[save(6)]
    Exposed(#[save(1)] Hwnd),
    /// WM_NCPAINT の wParam: ウィンドウの描き直す領域 (画面の座標。[`super::grow::repaint`]) が全体なら 1、他は送る間だけの領域のハンドル。
    #[save(7)]
    Repaint(#[save(1)] Hwnd),
    /// WM_GETMINMAXINFO の MINMAXINFO (送るときのウィンドウの枠から)。
    #[save(8)]
    MinMax(#[save(1)] Hwnd),
    /// WM_NCCALCSIZE (wParam 1) の NCCALCSIZE_PARAMS: 移す先の長方形 ([`super::User::placing`])、
    /// 今のウィンドウとクライアントの長方形、WINDOWPOS (後ろの窓 `after`、`flags`)。
    #[save(9)]
    CalcSize {
        /// ウィンドウ。
        #[save(1)]
        hwnd: Hwnd,
        /// Z 順で前に置くウィンドウ。
        #[save(2)]
        after: u32,
        /// SWP_* の組。
        #[save(3)]
        flags: u32,
    },
    /// 送るときのウィンドウの位置と大きさの WINDOWPOS ([`super::moving::standing`])。手続きが中身を変えたら扱わない。
    #[save(10)]
    Placed {
        /// ウィンドウ。
        #[save(1)]
        hwnd: Hwnd,
        /// Z 順で前に置くウィンドウ。
        #[save(2)]
        after: u32,
        /// SWP_* の組。
        #[save(3)]
        flags: u32,
    },
    /// [`Param::Placed`] に、動かすか枠を変える前のクライアントから変わらないもの (大きさ・左上) の旗も立てたもの。
    #[save(11)]
    Reshaped {
        /// ウィンドウ。
        #[save(1)]
        hwnd: Hwnd,
        /// Z 順で前に置くウィンドウ。
        #[save(2)]
        after: u32,
        /// SWP_* の組。
        #[save(3)]
        flags: u32,
        /// 動かすか枠を変える前のクライアントの長方形 (画面の座標)。
        #[save(4)]
        since: super::Rect,
    },
    /// WM_STYLECHANGING・WM_STYLECHANGED の STYLESTRUCT (前と後の様式)。手続きが中身を変えたら扱わない。
    #[save(12)]
    Style(#[save(1)] [u32; 2]),
    /// 一覧の項目の知らせの構造体 ([`super::derived::list::note_bytes`])。
    #[save(13)]
    Item(#[save(1)] super::derived::list::Note),
    /// 送るときのコントロールの状態の知らせ ([`super::inherited::notice_bytes`])。
    #[save(23)]
    Notice(#[save(1)] super::inherited::Notice),
    /// 文字を問う NMLVDISPINFO ([`super::inherited::listview::ask_bytes`])。
    #[save(24)]
    ListAsk {
        /// 一覧。
        #[save(1)]
        list: Hwnd,
        /// 問う項目。
        #[save(2)]
        ask: super::inherited::listview::Ask,
    },
    /// メニューの行を計るメッセージの中身。WM_UAHMEASUREMENUITEM は、戻った中身が既定の処理の書くものと違えば扱わない。
    #[save(14)]
    Measure(#[save(1)] super::menu::Measure),
    /// 送るときのウィンドウのメニューと、送る間だけのウィンドウの DC の WM_UAHINITMENU の中身 (枠を変えた後に
    /// 送るもの。guest/setmenu.golden)。
    #[save(15)]
    MenuInit(#[save(1)] Hwnd),
    /// 送るときのウィンドウのメニューと、送る間だけのウィンドウの DC の WM_UAHDRAWMENU の中身 ([`super::menu::draw_menu_bytes`])。
    #[save(16)]
    MenuDraw(#[save(1)] Hwnd),
    /// 送るときに ComboBox の選んでいる項目の文字と終わりの NUL (選んでいなければ空の文字)。
    #[save(17)]
    Chosen(#[save(1)] Hwnd),
    /// 送る間だけのウィンドウの DC で描く、メニューの行の項目の WM_UAHDRAWMENUITEM の中身 ([`super::menu::draw_item_bytes`])。
    #[save(18)]
    MenuItem {
        /// ウィンドウ。
        #[save(1)]
        hwnd: Hwnd,
        /// 最上段の項目の位置。
        #[save(2)]
        position: u32,
    },
    /// 送る間だけの、コントロールの DC (WM_CTLCOLOR* の wParam。[`super::control::paint::control_dc`])。
    #[save(19)]
    ControlDc {
        /// コントロール。
        #[save(1)]
        control: Hwnd,
        /// 更新の領域を取り出してそこだけに描くか (偽ならクライアントの全体)。
        #[save(2)]
        update: bool,
    },
    /// ボタンの NM_CUSTOMDRAW の NMCUSTOMDRAW ([`super::derived::paint::custom_draw`])。
    #[save(20)]
    CustomDraw {
        /// ボタン。
        #[save(1)]
        button: Hwnd,
        /// 描く DC。
        #[save(2)]
        dc: Hgdi,
        /// CDDS_* の段。
        #[save(3)]
        stage: u32,
    },
    /// WM_GETTEXT の `room` バイトの入れ物。戻った中身がウィンドウの文字でなければ扱わない。
    #[save(21)]
    Text {
        /// 文字のウィンドウ。
        #[save(1)]
        hwnd: Hwnd,
        /// 入れ物の大きさ。
        #[save(2)]
        room: u32,
    },
    /// 非活性にする WM_ACTIVATE の wParam: WA_INACTIVE と、送るときに最小化してあればその印。
    #[save(22)]
    Inactive(#[save(1)] Hwnd),
}

// 列の段はどれも二つの引数を持ち、列を作るたびに確保される。一番大きい形 (WINDOWPOS の中身) より大きい形を足さない。
const _: () = assert!(size_of::<Param>() <= 32);

/// 結果の確かめ方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Check {
    /// 結果を使わない。
    #[save(1)]
    Nothing,
    /// 結果を使わず、スレッドの最後のエラーを ERROR_SUCCESS にする (Windows 実機で手続きの後で 0 になるもの)。
    #[save(2)]
    Succeed,
    /// WM_ERASEBKGND の結果: 消去の求めを済ませ、0 なら「背景を消していない」を立てる
    /// (次の BeginPaint の fErase。Windows 実機 guest/gui.golden)。
    #[save(3)]
    Erase(#[save(1)] Hwnd),
    /// WM_NCPAINT の後: フォーカスを移したときの最後のエラーを 0 に戻す ([`Step::FocusBeforePaint`])。
    #[save(4)]
    FramePainted(#[save(1)] Hwnd),
    /// 0 なら扱わない (WM_NCACTIVATE で、変化を拒む結果)。
    #[save(5)]
    ZeroUnsupported,
    /// WM_GETMINMAXINFO の答えの追う大きさの範囲に、移す先の長方形を収める。
    #[save(6)]
    Track(#[save(1)] Hwnd),
    /// 一覧の項目の高さの答えを覚える ([`super::derived::list::measured`])。
    #[save(7)]
    Measured(#[save(1)] Hwnd),
    /// WM_NCCALCSIZE の答え: 移す先の長方形をウィンドウの長方形に、答えの長方形をクライアントにする。初めて見せるときの
    /// WM_SIZE と WM_MOVE ([`super::Window::size_pending`]) は、動かしても枠を変えても送っていないまま (Windows 実機
    /// guest/showmoved.golden・guest/setmenu.golden)。
    #[save(8)]
    CalcSize(#[save(1)] Hwnd),
    /// 見えるウィンドウの大きさを変える WM_NCCALCSIZE の答え: [`Check::CalcSize`] と同じ長方形にし、描いてある画素を残して描き直す
    /// 領域を覚える ([`super::reshape::resize`])。
    #[save(9)]
    Resize(#[save(1)] Hwnd),
    /// コントロールの色の問い: 答えのブラシと DC の色で、コントロールの部分を描く。
    #[save(10)]
    Control {
        /// コントロール。
        #[save(1)]
        control: Hwnd,
        /// 描く部分。
        #[save(2)]
        part: super::control::paint::Part,
    },
    /// WM_CTLCOLORBTN・WM_CTLCOLORSTATIC の、システムのクラスの手続きを受け継いだコントロールの答え ([`super::derived::paint::colored`])。
    #[save(11)]
    Colored {
        /// コントロール。
        #[save(1)]
        hwnd: Hwnd,
        /// 渡した DC。
        #[save(2)]
        dc: Hgdi,
    },
    /// 答えを、次の [`Step::Dialog`] か [`Step::List`] へ渡す。
    #[save(12)]
    Answer,
    /// NMLVDISPINFO の戻った pszText を、次の [`Step::List`] へ渡す。
    #[save(23)]
    ListText,
    /// WM_GETMINMAXINFO の答えが、送った既定のままであることを確かめる (最大化の長さと位置を替える手続きは測っていない)。
    #[save(24)]
    DefaultMinMax(#[save(1)] Hwnd),
    /// WM_CTLCOLORDLG の答えのブラシで、ウィンドウのクライアントの全体を DC `dc` に塗る (自分のクラスのダイアログの WM_ERASEBKGND)。
    #[save(13)]
    Fill {
        /// ウィンドウ。
        #[save(1)]
        hwnd: Hwnd,
        /// WM_ERASEBKGND の DC。
        #[save(2)]
        dc: u32,
    },
    /// 隠れたウィンドウを動かす SetWindowPos・MoveWindow の WM_WINDOWPOSCHANGING の後: 手続きが WINDOWPOS の旗に足した
    /// SWP_NOMOVE・SWP_NOSIZE に従って残りの段を決める ([`super::place::requested`])。
    #[save(14)]
    Requested(#[save(1)] Hwnd),
    /// ウィンドウのメニューの行の WM_UAHINITMENU の答え: 既定の処理の答えでなければ扱わない ([`super::menu::init::check_init`])。
    #[save(15)]
    MenuInit(#[save(1)] Hwnd),
    /// この値でなければ扱わない (Windows 実機の既定の処理と違う答え)。
    #[save(16)]
    Equals(#[save(1)] u32),
    /// 題名の欄のための WM_GETICON: 0 なら次の種類を尋ねる ([`super::caption::answered`])。
    #[save(17)]
    Icon {
        /// ウィンドウ。
        #[save(1)]
        hwnd: Hwnd,
        /// 尋ねた種類。
        #[save(2)]
        kind: super::caption::Kind,
    },
    /// 別のスレッドから送られたメッセージ: 手続きの戻り値を送り手へ答える ([`super::sent`])。
    #[save(18)]
    Reply(#[save(1)] kome::ThreadId),
    /// 別のスレッドから SendNotifyMessageA で送られたメッセージ: 手続きの間だけ送られた最中にし、答えは返さない ([`super::sent`])。
    #[save(19)]
    Notify,
    /// WM_QUERYOPEN の答えが 0 (元に戻すのを拒む) なら扱わない。
    #[save(20)]
    Opens,
    /// [`Check::Requested`] の、EndDeferWindowPos のもの: WM_WINDOWPOSCHANGED は束の列の終わりに回す。
    #[save(21)]
    Batched(#[save(1)] Hwnd),
    /// [`Check::CalcSize`] の、EndDeferWindowPos のもの: 移さずに、次の [`Step::Postpone`] に渡す。
    #[save(22)]
    BatchCalc(#[save(1)] Hwnd),
}

/// 送るメッセージ一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Send {
    /// 宛先。
    #[save(1)]
    pub hwnd: Hwnd,
    /// 番号。
    #[save(2)]
    pub message: u32,
    /// 引数。
    #[save(3)]
    pub wparam: Param,
    /// 引数。
    #[save(4)]
    pub lparam: Param,
    /// 結果の確かめ方。
    #[save(5)]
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

/// 送ったメッセージの、戻りで確かめること。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
struct Sent {
    #[save(1)]
    check: Check,
    /// 手続きが変えてはいけない中身と、その種類。
    #[save(2)]
    fixed: Option<(Vec<u8>, Fixed)>,
    /// 送る間だけの GDI のもの (手続きが戻ったら消す)。
    #[save(3)]
    lent: Option<Lent>,
}

/// 送る間だけの GDI のもの。一つのメッセージが渡すのは、どちらか一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Lent {
    /// DC。
    #[save(1)]
    Dc(#[save(1)] Hgdi),
    /// 領域。
    #[save(2)]
    Region(#[save(1)] Hgdi),
}

// 種類を持っても、送った記録 (列の積み重ねに毎回確保される) はハンドル一つのときより大きくならない。
const _: () = assert!(size_of::<Option<Lent>>() == size_of::<Option<Hgdi>>());

/// 手続きが変えてはいけない中身の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Fixed {
    /// WINDOWPOS。
    #[save(1)]
    Pos,
    /// STYLESTRUCT。
    #[save(2)]
    Style,
    /// 既定の処理が書いた後の UAHMEASUREMENUITEM。
    #[save(3)]
    Measure,
    /// WM_GETTEXT が書いた後の入れ物。
    #[save(4)]
    Text,
}

/// 送っている途中の列。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Sequence {
    #[save(1)]
    steps: VecDeque<Step>,
    #[save(2)]
    done: Done,
    #[save(3)]
    sent: Option<Sent>,
    /// 段の中で呼んだ API の列が上に積まれていて、それが終われば続きの段を処理するか (ShowWindowAsync の見せる段)。
    #[save(4, absent = false)]
    calling: bool,
}

const API: &str = "メッセージの列";

/// 列を始める。
///
/// # 契約
/// - 拒む: 段を処理できなければ `End`
/// - 後: スレッドの列の積み重ねに新しい列を積み、送る段で止まるか尽きるまで処理する @test(the_gui_scenario_matches_windows)
/// - 失敗: 変えうる ctx — 列を積んで段を処理する途中で止まる @test(an_unmappable_host_failure_stops_the_run)
/// - 順序: 段を積んだ順に処理し、尽きたら続きへ進む @test(the_window_scenario_translated_matches_windows)
pub(crate) fn run(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, steps: Vec<Step>, done: Done) -> Result<Reply, End> {
    ctx.dll_mut().sequences.entry(thread).or_default().push(Sequence { steps: steps.into(), done, sent: None, calling: false });
    next(ctx, thread)
}

/// ShowWindowAsync が積んだ指定を、取り出すスレッドが ShowWindow と同じに行う。手続きを呼び始めたなら、その答え。
///
/// # 契約
/// - 拒む: ShowWindow の拒む形
/// - 後: 壊れたウィンドウへは何もしない。手続きを呼ぶなら、今の列は呼んだ列が終わってから続く @test(sake::guests showcmds::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 見せる列を始めた後で止まる
#[flux_rs::spec(fn(&mut Ctx<User>, ThreadId, Hwnd, u32) -> Result<Option<Reply>, End>)]
fn show_later(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd, command: u32) -> Result<Option<Reply>, End> {
    if ctx.dll().window(hwnd.0).is_none() {
        return Ok(None);
    }
    let depth = ctx.dll().sequences.get(&thread).map(Vec::len).absent(Absent::NotFound, 0);
    let reply = super::input::api::show_window(ctx, (hwnd, sake::win::args::ShowCommand(command)))?;
    let below = depth.checked_sub(1).and_then(|at| ctx.dll_mut().sequences.get_mut(&thread).filter(|stack| stack.len() > depth)?.get_mut(at));
    match below {
        Some(below) => {
            below.calling = true;
            // 見せる指定で手続きを呼んだ後の最後のエラーは 0 になり、隠した後は変わらない (guest/showasync.golden の own.again.take と
            // own.twice.show)。
            if command != super::input::api::SW_HIDE {
                below.steps.push_front(Step::Succeed);
            }
            Ok(Some(reply))
        }
        None if matches!(reply, Reply::Return(_)) => Ok(None),
        None => Err(state("列を持たない見せ方が手続きを呼んだ")),
    }
}

/// 段 `steps` を今のスレッドで送り、終われば `value` を返す。
///
/// # 契約
/// - 拒む: [`run`] の拒むもの
/// - 後: 段の列を始める @test(sake::wizard wizlist_matches_japanese_windows) @test(sake::guests listview::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 列を始めた後で止まる
#[flux_rs::spec(fn(&mut Ctx<User>, Vec<Step>, u32) -> Result<Reply, End>)]
pub(crate) fn answering(ctx: &mut Ctx<'_, '_, User>, steps: Vec<Step>, value: u32) -> Result<Reply, End> {
    let thread = ctx.thread();
    run(ctx, thread, steps, Done::Value(value))
}

/// WM_NCCALCSIZE の答え `first` から、ウィンドウ `hwnd` の移す先の長方形とクライアントの長方形。移す先は忘れる。
///
/// # 契約
/// - 拒む: 移す先を覚えていない、答えの切れ端が短い、ウィンドウが無いなら内部の不変条件の違反
/// - 後: 覚えた移す先と、画面の座標に直したクライアント @test(sake::guests movewin::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 移す先を忘れた後で止まる
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Option<&[u8]>) -> Result<(super::Rect, super::Rect), End>)]
fn calculated(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, first: Option<&[u8]>) -> Result<(super::Rect, super::Rect), End> {
    let rect = ctx.dll_mut().placing.remove(&hwnd).ok_or(state("移す先の長方形が無い"))?;
    let family = ctx.dll().window(hwnd.0).ok_or(state("移すウィンドウが無い"))?.family;
    Ok((rect, super::moving::heard(ctx.dll(), family, super::Rect::from_bytes(calc_client(first)?))?))
}

/// 送ったメッセージの手続きが戻った。
///
/// # 契約
/// - 拒む: 送っている列か送った記録が無い、確かめる値が 0、または手続きが WINDOWPOS を書き換えれば `End`
/// - 後: 送った DC を消し、結果を確かめて (消去の印を書き) 次の段を処理する @test(the_gui_scenario_matches_windows)
/// - 失敗: 変えうる ctx — 送った記録を取り出した後で止まる @test(an_unmappable_host_failure_stops_the_run)
#[flux_rs::spec(fn(&mut Ctx<User>, ThreadId, u32, &[Vec<u8>]) -> Result<Reply, End>)]
pub(crate) fn returned(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
    let sequence = ctx.dll_mut().sequences.get_mut(&thread).and_then(|stack| stack.last_mut()).ok_or(state("送っている列が無い"))?;
    let sent = sequence.sent.take().ok_or(state("送ったメッセージの記録が無い"))?;
    let first = contents.first().map(Vec::as_slice);
    match sent.check {
        Check::Nothing => {}
        Check::Succeed => ctx.set_last_error(sake::win::error::WinError::SUCCESS)?,
        Check::Answer => {
            if let Some(Step::Dialog { answer, .. } | Step::List { answer, .. } | Step::Tab { answer, .. }) = sequence.steps.front_mut() {
                *answer = result;
            }
        }
        Check::ListText => {
            let text = first.and_then(super::inherited::listview::answered).ok_or(unsupported(API, User32Case::NonDefaultAnswer))?;
            if let Some(Step::List { answer, .. }) = sequence.steps.front_mut() {
                *answer = text;
            }
        }
        Check::DefaultMinMax(hwnd) => {
            let window = ctx.dll().window(hwnd.0).ok_or(state("ウィンドウが無い"))?;
            let era = crate::frame::era(API, ctx.core())?;
            let sent = crate::frame::min_max(ctx.dll().desktop.screen(), crate::frame::window_insets(API, era, window, ctx.dll().roles.of(hwnd))?);
            if first != Some(sent.as_slice()) {
                return Err(unsupported(API, User32Case::MaximizeSizeChanged));
            }
        }
        Check::FramePainted(hwnd) => {
            if let Some(window) = ctx.dll_mut().windows.get_mut(hwnd) {
                window.border.painted();
            }
            settle(ctx, hwnd)?;
        }
        Check::Fill { hwnd, dc } => {
            if ctx.dll().window(hwnd.0).is_some() {
                let area = window_bounds(ctx, hwnd)?;
                let side = |length: i64| i32::try_from(length).map_err(|_| state("クライアントの長さが 32 ビットに収まらない"));
                super::needs::erase_background(ctx, dc, sake_gdi32::ClassBrush::Handle(result), side(area.right)?, side(area.bottom)?)?;
            }
        }
        Check::Measured(list) => super::derived::list::measured(ctx, list, first.ok_or(state("MEASUREITEMSTRUCT"))?)?,
        Check::Colored { hwnd, dc } => super::derived::paint::colored(ctx, hwnd, dc, result)?,
        Check::Track(hwnd) => {
            let rect = ctx.dll().placing.get(&hwnd).copied().ok_or(state("移す先の長方形が無い"))?;
            let tracked = first.and_then(|info| super::frame::tracked(rect, info)).ok_or(state("WM_GETMINMAXINFO の MINMAXINFO"))?;
            ctx.dll_mut().placing.insert(hwnd, tracked);
        }
        Check::CalcSize(hwnd) => {
            let (rect, client) = calculated(ctx, hwnd, first)?;
            let (user, surfaces, _) = super::needs::surfaces(ctx);
            user.place(surfaces, hwnd, rect, client).ok_or(state("移すウィンドウが無い"))?;
        }
        Check::BatchCalc(hwnd) => {
            let (rect, client) = calculated(ctx, hwnd, first)?;
            let front = ctx.dll_mut().sequences.get_mut(&thread).and_then(|stack| stack.last_mut()).and_then(|sequence| sequence.steps.front_mut());
            let Some(Step::Postpone(commit)) = front else {
                return Err(state("束の大きさの答えを受ける段が無い"));
            };
            commit.change = crate::defer::Change::Place { hwnd, rect, client };
        }
        Check::Resize(hwnd) => {
            let (rect, client) = calculated(ctx, hwnd, first)?;
            super::reshape::resize(ctx, hwnd, rect, client)?;
        }
        Check::ZeroUnsupported => {
            if result == 0 {
                return Err(unsupported(API, User32Case::NcActivateRefused));
            }
        }
        Check::Opens => {
            if result == 0 {
                return Err(unsupported(API, User32Case::QueryOpenRefused));
            }
        }
        Check::Requested(hwnd) | Check::Batched(hwnd) => {
            let batched = matches!(sent.check, Check::Batched(_));
            let asked = first.ok_or(state("WM_WINDOWPOSCHANGING の WINDOWPOS"))?;
            let (sent, _) = sent.fixed.ok_or(state("WM_WINDOWPOSCHANGING の WINDOWPOS"))?;
            let mut steps = super::place::requested(ctx, hwnd, &sent, asked)?;
            if batched {
                steps = crate::defer::held(ctx.dll_mut(), steps)?;
            }
            let sequence = ctx.dll_mut().sequences.get_mut(&thread).and_then(|stack| stack.last_mut()).ok_or(state("送っている列が無い"))?;
            for step in steps.into_iter().rev() {
                sequence.steps.push_front(step);
            }
            return next(ctx, thread);
        }
        Check::MenuInit(hwnd) => super::menu::init::check_init(ctx.dll(), hwnd, result)?,
        Check::Equals(expected) => {
            if result != expected {
                return Err(unsupported(API, User32Case::NonDefaultAnswer));
            }
        }
        Check::Icon { hwnd, kind } => {
            if let Some(step) = super::caption::answered(ctx.dll_mut(), hwnd, kind, result) {
                let sequence = ctx.dll_mut().sequences.get_mut(&thread).and_then(|stack| stack.last_mut()).ok_or(state("送っている列が無い"))?;
                sequence.steps.push_front(step);
            }
        }
        Check::Reply(sender) => {
            let replied = super::msg::queue(ctx.dll_mut(), thread)?.replying.end(Sender::Waiting(sender)).ok_or(state("返った手続きの送り手が一番内側の送り手でない"))?;
            // ReplyMessage で先に答えた送り手は、もう待っていない。
            if !replied {
                let (user, _, env) = ctx.parts();
                super::sent::answer(user, env, sender, result)?;
            }
        }
        Check::Notify => {
            super::msg::queue(ctx.dll_mut(), thread)?.replying.end(Sender::Notify).ok_or(state("返った手続きの知らせが一番内側の送り手でない"))?;
        }
        Check::Erase(hwnd) => {
            if let Some(window) = ctx.dll_mut().windows.get_mut(hwnd) {
                window.erase = false;
                window.unerased = result == 0;
            }
        }
        Check::Control { control, part } => {
            let Some(Lent::Dc(dc)) = sent.lent else { return Err(state("コントロールの DC が無い")) };
            super::control::paint::draw(ctx, control, part, dc, result)?;
        }
    }
    // 描く確かめが使い終わってから消す。
    match sent.lent {
        Some(Lent::Dc(dc)) => super::needs::discard_dc(ctx, dc),
        Some(Lent::Region(region)) => super::needs::discard_region(ctx, region),
        None => {}
    }
    if let Some((bytes, fixed)) = sent.fixed
        && first.is_none_or(|got| got != bytes.as_slice())
    {
        return Err(match fixed {
            Fixed::Pos => unsupported(API, User32Case::WindowPosRewritten),
            Fixed::Style => unsupported(API, User32Case::StyleStructRewritten),
            Fixed::Measure => unsupported(API, User32Case::UahMeasureChanged),
            Fixed::Text => unsupported(API, User32Case::NonDefaultAnswer),
        });
    }
    next(ctx, thread)
}

/// WM_NCCALCSIZE の答えの、最初の長方形 (クライアント) の 16 バイト。
///
/// # 契約
/// - 拒む: 中身が 16 バイトに足りなければ内部の不変条件の違反
/// - 後: 始めの 16 バイト @test(sake::guests formmove::the_default_host_matches_windows)
fn calc_client(contents: Option<&[u8]>) -> Result<[u8; 16], End> {
    contents.and_then(|bytes| bytes.first_chunk()).copied().ok_or(state("NCCALCSIZE_PARAMS"))
}

/// 次の段を処理する。送る段で止まり、尽きたら続きへ進む。
fn next(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId) -> Result<Reply, End> {
    loop {
        let sequence = ctx.dll_mut().sequences.get_mut(&thread).and_then(|stack| stack.last_mut()).ok_or(state("送っている列が無い"))?;
        let Some(step) = sequence.steps.pop_front() else {
            let ended = ctx.dll_mut().sequences.get_mut(&thread).and_then(Vec::pop).ok_or(state("送っている列が無い"))?;
            return finish(ctx, thread, ended.done);
        };
        let expanded = match step {
            Step::Send(send) => {
                if let Some(receiver) = ctx.dll().window(send.hwnd.0).map(|window| window.thread).filter(|owner| *owner != thread) {
                    return send_across(ctx, thread, receiver, send);
                }
                if send.message == input::WM_ACTIVATE && matches!(send.wparam, Param::Value(input::WA_INACTIVE) | Param::Inactive(_))
                {
                    let moves = ctx.dll().desktop.pointer.moves();
                    if let Some(window) = ctx.dll_mut().windows.get_mut(send.hwnd) {
                        window.deactivations = window.deactivations.checked_add(1).ok_or(state("WM_ACTIVATE の回数が 32 ビットを超えた"))?;
                        window.left = moves;
                        let now = window.deactivations;
                        let alarms = ctx.dll().desktop.feeds.lost(send.hwnd, now);
                        input::ring(ctx.env(), alarms)?;
                    }
                }
                let sender = send.check.sender();
                if let Some(sender) = sender {
                    super::msg::queue(ctx.dll_mut(), thread)?.replying.begin(sender);
                }
                if let Some(reply) = send_now(ctx, thread, send)? {
                    return Ok(reply);
                }
                // 宛先が既に無い。答えを待つ送り手は 0 を受け取る。
                if let Some(sender) = sender {
                    super::msg::queue(ctx.dll_mut(), thread)?.replying.end(sender).ok_or(state("宛先の無い手続きの送り手が一番内側の送り手でない"))?;
                    if let Sender::Waiting(waiting) = sender {
                        let (user, _, env) = ctx.parts();
                        super::sent::answer(user, env, waiting, 0)?;
                    }
                }
                Vec::new()
            }
            Step::Dialog { act, answer } => super::dialog::navigate::act(ctx, act, answer)?,
            Step::List { list, act, answer } => super::inherited::listview::act(ctx, list, act, answer)?,
            Step::Tab { tab, act, answer } => super::inherited::tab::input::act(ctx, tab, act, answer)?,
            Step::Finish(value) => {
                let sequence = ctx.dll_mut().sequences.get_mut(&thread).and_then(|stack| stack.last_mut()).ok_or(state("送っている列が無い"))?;
                sequence.done = Done::Value(value);
                Vec::new()
            }
            Step::Focus(hwnd) => {
                let steps = focus(ctx, thread, hwnd)?;
                settled(ctx, hwnd, steps)
            }
            Step::FocusIfNone(hwnd) => {
                let steps = focus_if_none(ctx, thread, hwnd)?;
                settled(ctx, hwnd, steps)
            }
            Step::AskIcons(hwnd) => super::caption::ask_icons(ctx.dll_mut(), hwnd),
            Step::LoadCaption => if super::caption::load_caption(ctx.dll_mut()) { vec![Step::Succeed] } else { Vec::new() },
            Step::FocusActivated(hwnd) => focus(ctx, thread, hwnd)?,
            Step::FocusBeforePaint(hwnd) => focus_if_none(ctx, thread, hwnd)?,
            Step::Repaint(hwnd) => super::control::paint::repaint_steps(ctx.dll(), hwnd)?,
            Step::Owner { hwnd, action, update } => super::control::owner_steps(ctx, hwnd, (action, update))?,
            Step::Paint(hwnd) => {
                if needs_paint(ctx.dll(), hwnd) { vec![Step::Send(Send::values(hwnd, Words { message: super::retrieve::WM_PAINT, wparam: 0, lparam: 0 })), Step::Painted(hwnd)] } else { Vec::new() }
            }
            Step::Painted(hwnd) => super::paint::erase_step(ctx.dll(), hwnd).into_iter().collect(),
            Step::Accelerate(route, stage) => super::accel::stage_steps(ctx.dll(), route, stage)?,
            Step::Unfocus => unfocus(ctx, thread),
            Step::DropFocus => drop_focus(ctx, thread),
            Step::Derived { hwnd, dc, stage } => {
                super::derived::paint::advance(ctx, hwnd, dc, stage)?;
                Vec::new()
            }
            Step::CarryShown(hwnd) => super::reshape::carry_shown(ctx, hwnd)?,
            Step::Reframe(hwnd) => super::display::fullscreen::reframe_steps(ctx, hwnd),
            Step::SameClient { hwnd, client } => super::place::reframe::same_client(ctx.dll(), hwnd, client).map(|()| Vec::new())?,
            Step::Effect(effect) => {
                if effect.shows_top() {
                    ctx.mark(sake::win::companions::Deed::Show);
                }
                let (user, surfaces, env) = super::needs::surfaces(ctx);
                input::apply(user, surfaces, env, effect)?;
                Vec::new()
            }
            Step::Quiet(hwnd) => {
                super::control::paint::quiet(ctx, hwnd)?;
                Vec::new()
            }
            Step::ShowAsync { hwnd, command } => {
                if let Some(reply) = show_later(ctx, thread, hwnd, command)? {
                    return Ok(reply);
                }
                Vec::new()
            }
            Step::Deferred(entry) => crate::defer::arrange(ctx, entry)?,
            Step::Postpone(commit) => {
                let sequence = ctx.dll_mut().sequences.get_mut(&thread).and_then(|stack| stack.last_mut()).ok_or(state("送っている列が無い"))?;
                sequence.steps.push_back(Step::Commit(commit));
                Vec::new()
            }
            Step::Commit(commit) => {
                let changed = crate::defer::commit(ctx, commit)?;
                let sequence = ctx.dll_mut().sequences.get_mut(&thread).and_then(|stack| stack.last_mut()).ok_or(state("送っている列が無い"))?;
                sequence.steps.push_back(changed);
                Vec::new()
            }
            Step::Succeed => {
                ctx.set_last_error(sake::win::error::WinError::SUCCESS)?;
                Vec::new()
            }
            Step::Error(error) => {
                ctx.set_last_error(error)?;
                Vec::new()
            }
        };
        let sequence = ctx.dll_mut().sequences.get_mut(&thread).and_then(|stack| stack.last_mut()).ok_or(state("送っている列が無い"))?;
        for step in expanded.into_iter().rev() {
            sequence.steps.push_front(step);
        }
    }
}

/// 別のスレッド `receiver` のウィンドウへ段 `send` を送り、答えまで `thread` を止める。答えは [`returned`] が確かめる。
///
/// # 契約
/// - 拒む: 書き換えられた中身を読む段 (枠と大きさを決める段) と送り手へ答える段は、呼んだスレッドのウィンドウだけに送るので、内部の不変条件の違反。[`super::sent::send_step`] の拒むもの
/// - 後: 送った記録を残し、答えを待って止まる @test(sake::guests otherwin::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 送った記録を残した後で止まる
fn send_across(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, receiver: ThreadId, send: Send) -> Result<Reply, End> {
    match send.check {
        Check::Nothing | Check::Succeed | Check::Erase(_) | Check::FramePainted(_) | Check::ZeroUnsupported | Check::Opens | Check::Equals(_) | Check::Answer | Check::ListText | Check::Icon { .. } | Check::MenuInit(_) => {}
        Check::Requested(_) | Check::Batched(_) | Check::BatchCalc(_) | Check::Track(_) | Check::DefaultMinMax(_) | Check::CalcSize(_) | Check::Resize(_) | Check::Reply(_) | Check::Notify | Check::Control { .. } | Check::Colored { .. } | Check::Fill { .. } | Check::Measured(_) => {
            return Err(state("自分のウィンドウだけに送る段の宛先が別のスレッドのウィンドウ"));
        }
    }
    let sequence = ctx.dll_mut().sequences.get_mut(&thread).and_then(|stack| stack.last_mut()).ok_or(state("送っている列が無い"))?;
    // 引数の中身と DC は受け手が作って確かめる。
    sequence.sent = Some(Sent { check: send.check, fixed: None, lent: None });
    super::sent::send_step(ctx, API, receiver, send)
}

/// 列を送り終えた。
fn finish(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, done: Done) -> Result<Reply, End> {
    match done {
        Done::Value(value) => match ctx.dll_mut().sequences.get_mut(&thread).and_then(|stack| stack.last_mut()).filter(|below| below.calling) {
            Some(below) => {
                below.calling = false;
                next(ctx, thread)
            }
            None => Ok(Reply::Return(value)),
        },
        Done::LongPtr(value) => Ok(Reply::Return64(sign_extended(value))),
        Done::Retrieve(retrieve) => super::retrieve::resumed(ctx, thread, retrieve),
        Done::Destroy(it) => super::destroy::resume(ctx, it),
        Done::Refocus(hwnd) => focus_after_activation(ctx, thread, hwnd),
        Done::BeginPaint(painting) => super::paint::begin_paint_done(ctx, painting),
        Done::MenuBar(placing) => super::menu::placed(ctx, placing),
        Done::ModalBegin(hwnd) => super::dialog::modal::begin(ctx, thread, hwnd),
        Done::DialogFocus { hwnd, visible } => super::dialog::show::focused(ctx, thread, hwnd, visible),
        Done::DialogShow(hwnd) => super::dialog::show::start(ctx, thread, hwnd),
        Done::Modal(hwnd) => super::dialog::modal::next(ctx, thread, hwnd),
        Done::DialogItem(hwnd) => super::dialog::children::built(ctx, thread, hwnd),
        Done::Menu => super::menu::tracking::advance(ctx, thread),
        Done::Press(hwnd) => super::inherited::listview::awaiting(ctx, thread, hwnd),
        Done::OpenDialog => super::dialog::owner::open(ctx, thread),
        Done::RenderingLost { hwnd, caller } => super::api::send(ctx, hwnd, super::defproc::WM_DWMNCRENDERINGCHANGED, Arg::Value(0), Arg::Value(0), caller.then()),
        Done::MenuRect(relaying) => super::menu::rect::relaid(ctx, relaying),
    }
}
