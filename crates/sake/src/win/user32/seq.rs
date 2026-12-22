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

use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use std::collections::VecDeque;

use kome::ThreadId;

use super::sent::Sender;
use super::retrieve::Retrieve;
use super::{Hwnd, input};
use super::control::OwnControl;
use crate::end::End;
use crate::win::api::unsupported;
use crate::win::callback::{Arg, Callback, Then};
use crate::win::gdi32::Hgdi;
use crate::win::gdi32::surface::{Area, Region};
use crate::win::{Reply, state};

/// WM_SETFOCUS。
pub const WM_SETFOCUS: u32 = 0x0007;
/// WM_KILLFOCUS。
pub const WM_KILLFOCUS: u32 = 0x0008;
/// WM_IME_SETCONTEXT。
pub const WM_IME_SETCONTEXT: u32 = 0x0281;
/// WM_IME_SETCONTEXT の lParam (ISC_SHOWUIALL)。
pub const ISC_SHOWUIALL: u32 = 0xC000_000F;

/// SWP_NOCLIENTSIZE (WINDOWPOS の flags の、クライアントの大きさが変わらない印)。
pub const SWP_NOCLIENTSIZE: u32 = 0x0800;
/// SWP_NOCLIENTMOVE (WINDOWPOS の flags の、クライアントの位置が変わらない印)。
pub const SWP_NOCLIENTMOVE: u32 = 0x1000;

/// WINDOWPOS。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowPos {
    /// ウィンドウ。
    pub hwnd: Hwnd,
    /// Z 順で前に置くウィンドウ (0 なら HWND_TOP)。
    pub after: u32,
    /// 位置と大きさ。
    pub rect: [i32; 4],
    /// SWP_* の組。
    pub flags: u32,
}

impl WindowPos {
    /// 28 バイトの形。
    ///
    /// # 契約
    /// - 後: WINDOWPOS の 28 バイトの形 (hwnd、後ろの窓、x、y、cx、cy、flags) @test(the_window_scenario_translated_matches_windows)
    #[must_use]
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
    #[flux_rs::spec(fn(Self) -> Vec<u8>)]
    pub fn bytes(self) -> Vec<u8> {
        let [x, y, cx, cy] = self.rect.map(i32::cast_unsigned);
        crate::guest::le_bytes(&[self.hwnd.0, self.after, x, y, cx, cy, self.flags])
    }
}

/// 引数の中身。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Param {
    /// 値。
    Value(u32),
    /// WINDOWPOS (引数はスタックに置いた中身のアドレス)。手続きが中身を変えたら扱わない。
    Pos(WindowPos),
    /// 送る間だけのウィンドウの DC (描ける範囲は更新の領域、無ければクライアントの全体)。
    Dc,
    /// 送る間だけの領域のハンドル (クライアントの一部だけを描き直す WM_NCPAINT。[`super::exposure::frame_region`] が作る)。
    Region(Hgdi),
    /// WM_GETMINMAXINFO の MINMAXINFO (送るときのウィンドウの枠から)。
    MinMax(Hwnd),
    /// WM_NCCALCSIZE (wParam 1) の NCCALCSIZE_PARAMS: 移す先の長方形 ([`super::User::placing`])、
    /// 今のウィンドウとクライアントの長方形、WINDOWPOS (後ろの窓 `after`、`flags`)。
    CalcSize {
        /// ウィンドウ。
        hwnd: Hwnd,
        /// Z 順で前に置くウィンドウ。
        after: u32,
        /// SWP_* の組。
        flags: u32,
    },
    /// 送るときのウィンドウの位置と大きさの WINDOWPOS ([`super::moving::standing`])。手続きが中身を変えたら扱わない。
    Placed {
        /// ウィンドウ。
        hwnd: Hwnd,
        /// Z 順で前に置くウィンドウ。
        after: u32,
        /// SWP_* の組。
        flags: u32,
        /// 動かすか枠を変える前のクライアントの長方形 (画面の座標)。あれば、そこから変わらないものの旗も立てる。
        since: Option<super::Rect>,
    },
    /// WM_STYLECHANGING・WM_STYLECHANGED の STYLESTRUCT (前と後の様式)。手続きが中身を変えたら扱わない。
    Style([u32; 2]),
    /// メニューの行を計るメッセージの中身。WM_UAHMEASUREMENUITEM は、戻った中身が既定の処理の書くものと違えば扱わない。
    Measure(super::menu::Measure),
    /// 送るときのウィンドウのメニューと、送る間だけのウィンドウの DC の WM_UAHINITMENU の中身 (枠を変えた後に
    /// 送るもの。guest/setmenu.golden)。
    MenuInit(Hwnd),
    /// 送るときのウィンドウのメニューと、送る間だけのウィンドウの DC の WM_UAHDRAWMENU の中身 ([`super::menu::draw_menu_bytes`])。
    MenuDraw(Hwnd),
    /// 送る間だけの、コントロール (宛先でなくその子孫) へ描く、コントロールのフォントを選んだ DC (WM_CTLCOLOR*)。
    Canvas(Hwnd),
    /// 送るときに ComboBox の選んでいる項目の文字と終わりの NUL (選んでいなければ空の文字)。
    Chosen(Hwnd),
    /// 送る間だけのウィンドウの DC で描く、メニューの行の項目の WM_UAHDRAWMENUITEM の中身 ([`super::menu::draw_item_bytes`])。
    MenuItem {
        /// ウィンドウ。
        hwnd: Hwnd,
        /// 最上段の項目の位置。
        position: u32,
    },
}

/// 結果の確かめ方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Check {
    /// 結果を使わない。
    Nothing,
    /// WM_ERASEBKGND の結果: 消去の求めを済ませ、0 なら「背景を消していない」を立てる
    /// (次の BeginPaint の fErase。Windows 実機 guest/gui.golden)。
    Erase(Hwnd),
    /// 0 なら扱わない (変化を拒む結果)。
    ZeroUnsupported(User32Case),
    /// WM_GETMINMAXINFO の答えの追う大きさの範囲に、移す先の長方形を収める。
    Track(Hwnd),
    /// WM_NCCALCSIZE の答え: 移す先の長方形をウィンドウの長方形に、答えの長方形をクライアントにする。初めて見せるときの
    /// WM_SIZE と WM_MOVE ([`super::Window::size_pending`]) は、動かしても枠を変えても送っていないまま (Windows 実機
    /// guest/showmoved.golden・guest/setmenu.golden)。
    CalcSize(Hwnd),
    /// この値でなければ扱わない (Windows 実機の既定の処理と違う答え)。
    Equals(u32),
    /// 別のスレッドから送られたメッセージ: 手続きの戻り値を送り手へ答える ([`super::sent`])。
    Reply(kome::ThreadId),
    /// 別のスレッドから SendNotifyMessageA で送られたメッセージ: 手続きの間だけ送られた最中にし、答えは返さない ([`super::sent`])。
    Notify,
    /// TranslateAcceleratorA のメニューの知らせ (WM_INITMENU・WM_INITMENUPOPUP) の後: ウィンドウのメニューと番号の場所が
    /// 送る前と違えば扱わない ([`super::accel::same_place`]。知らせの中でメニューを変えた後の振る舞いは測っていない)。
    SamePlace {
        /// ウィンドウ。
        hwnd: Hwnd,
        /// WM_COMMAND の番号。
        cmd: u16,
        /// 送る前のメニューと番号の場所。
        before: (u32, super::accel::Place),
    },
    /// WM_CTLCOLOR* の答えのブラシと、送った DC の色で、コントロールの部分を描く。
    Paint {
        /// コントロール。
        control: Hwnd,
        /// 描く部分。
        part: super::control::repaint::Part,
    },
    /// WM_CTLCOLORDLG の答えのブラシで、ダイアログのクライアントの全体を DC に塗る。
    Fill {
        /// ダイアログ。
        hwnd: Hwnd,
        /// WM_ERASEBKGND の DC。
        dc: u32,
    },
}

/// 送るメッセージ一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(Hwnd, u32, u32, u32) -> Send)]
    pub const fn values(hwnd: Hwnd, message: u32, wparam: u32, lparam: u32) -> Send {
        Send { hwnd, message, wparam: Param::Value(wparam), lparam: Param::Value(lparam), check: Check::Nothing }
    }

    /// 手続きが ControlProc のままのコントロールへ、値の引数で、結果を使わない。
    ///
    /// # 契約
    /// - 後: 値の引数で、結果を確かめない送る段 (受けるのは ControlProc) @test(sake::guests dialog::the_default_host_matches_windows)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (写すだけ)
    #[flux_rs::spec(fn(OwnControl, u32, u32, u32) -> Send)]
    pub const fn control(control: OwnControl, message: u32, wparam: u32, lparam: u32) -> Send {
        Send { hwnd: control.hwnd(), message, wparam: Param::Value(wparam), lparam: Param::Value(lparam), check: Check::Nothing }
    }
}

/// 状態を変える段。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// 見えるようにし、Z 順の先頭に置き、描き直しを要るにする。
    Show(Hwnd),
    /// WM_INITDIALOG の後のダイアログを見える状態にする ([`Effect::Show`] と違い、WS_VISIBLE のゲストのクラスの子があってよい)。
    ShowDialog(Hwnd),
    /// 隠し、Z 順から外す。
    Hide(Hwnd),
    /// 見えない親の子に WS_VISIBLE を立てる (描くところが無いので描き直しは要らない)。
    ShowChild(Hwnd),
    /// 見えない親の子から WS_VISIBLE を下ろす。
    HideChild(Hwnd),
    /// スレッドの今のカーソルを替える (WM_SETCURSOR の既定の処理)。
    Point {
        /// スレッド。
        thread: ThreadId,
        /// 新しいカーソル。
        cursor: super::cursor::Hcursor,
    },
    /// 子を兄弟の並びの端へ動かす。
    Reorder {
        /// 子。
        hwnd: Hwnd,
        /// 並びのどちらの端か。
        end: super::child::Edge,
    },
    /// 活性のウィンドウにし、Z 順の先頭に置く。
    Activate(Hwnd),
    /// 活性のウィンドウにし、Z 順の先頭に置くが、前面にはしない (他のアプリが前面のまま)。
    ActivateBehind(Hwnd),
    /// 前面でなかった活性のウィンドウを前面にする。
    Foreground,
    /// 活性のウィンドウが終わる: 何も送らずに、活性とその中のフォーカスを無くす (隠れたままのダイアログの EndDialog。Windows
    /// 実機 guest/dlgheld.golden の ended focus)。
    Deactivate(Hwnd),
    /// ウィンドウの並びが変わった: カーソルの下のウィンドウへ WM_MOUSEMOVE を作る。
    Arranged,
    /// クライアントの全体を更新の領域にして消去を求める (大きさが 0 だったクライアントを広げた。Windows 実機 guest/swpmove.golden)。
    Invalidate(Hwnd),
    /// 更新の領域を空にする (描き直しを済ませた)。
    Validate(Hwnd),
    /// メニューの行を、非活性の色で (`inactive`) か活性の色で描いたことにする (UAHMENU の旗)。
    BarDrawn {
        /// メニュー。
        menu: u32,
        /// 非活性の色で描くか。
        inactive: bool,
    },
    /// 移す先の長方形 ([`super::User::placing`]) を忘れる (長方形の変わらない MoveWindow の WM_WINDOWPOSCHANGING の後)。
    Unplace(Hwnd),
    /// 大きさを変えずに、移す先の長方形 ([`super::User::placing`]) へ、子孫も一緒に動かす (位置だけの変わる MoveWindow・SetWindowPos)。
    Slide(Hwnd),
    /// Z 順の先頭へ置く。
    Raise(Hwnd),
    /// 拡張様式を替える (WM_STYLECHANGING と WM_STYLECHANGED の間。DragAcceptFiles)。
    ExStyle {
        /// ウィンドウ。
        hwnd: Hwnd,
        /// 新しい拡張様式。
        value: u32,
    },
    /// 見せたダイアログの中の子を、WM_NCPAINT から描き直しの要るものにする。
    Expose(Hwnd),
    /// 見える親の中で見せた子の所を、親と、子とその見える子孫の描き直しの要るものにする ([`super::exposure::covered`])。
    Covered(Hwnd),
    /// 見える親の中で隠した子の所を、親の描き直しの要るものにする ([`super::exposure::uncovered`])。
    Uncovered(Hwnd),
    /// 見える親の中で、左上を変えずに大きさを `old` から変えた子の、変わった所を描き直しの要るものにする ([`super::exposure::resized`])。
    Resized {
        /// 子。
        hwnd: Hwnd,
        /// 前の長方形 (画面の座標)。
        old: super::Rect,
    },
    /// 描いたウィンドウの面をホストへ見せる ([`super::paint::present`])。
    Present(Hwnd),
    /// マウスの捕まえを替える (ボタンのコントロール。外した先へは何も送らない)。
    Capture(Option<Hwnd>),
    /// ボタンのコントロールの状態を替える。
    Button {
        /// ボタン。
        hwnd: Hwnd,
        /// 替え方。
        change: super::control::button::Change,
    },
    /// WS_DISABLED を替える (WM_CANCELMODE と WM_ENABLE の間)。
    Disabled {
        /// ウィンドウ。
        hwnd: Hwnd,
        /// 止めるか。
        disabled: bool,
    },
}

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
    /// そのスレッドのフォーカスを外す。
    Unfocus,
    /// そのスレッドのフォーカスを、WM_KILLFOCUS を送らずに外す (WM_IME_SETCONTEXT (0) だけを送る。Windows 実機
    /// guest/showframed.golden: 前面でない活性のウィンドウを壊すとき)。
    DropFocus,
    /// 状態を変える。
    Effect(Effect),
    /// コントロールの、親に色を問わない部分を描く ([`super::control::repaint::quiet`])。
    Quiet(Hwnd),
    /// そのスレッドの最後のエラーを ERROR_SUCCESS にする (Windows 実機で列の途中で 0 になるところ)。
    Succeed,
    /// そのスレッドの最後のエラーをこの値にする (Windows 実機で列の途中で失敗の値になるところ)。
    Error(crate::win::error::WinError),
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
    BeginPaint(super::paint::Painting),
    /// メニューの行を並べ、WM_NCCALCSIZE の長方形を書く。
    MenuBar(super::menu::Placing),
    /// 見せ終えたモーダルのダイアログのメッセージの輪を始める。
    ModalBegin(Hwnd),
    /// モーダルのダイアログのメッセージの輪を続ける。
    Modal(Hwnd),
    /// 持ち主を止め終えたダイアログ ([`super::User::openings`] の最後) を作る。
    OpenDialog,
    /// GetMenuItemRect の忘れた行を並べ直し、長方形を書く。
    MenuRect(super::menu::rect::Relaying),
}

/// 送ったメッセージの、戻りで確かめること。
#[derive(Clone, Debug, PartialEq, Eq)]
struct Sent {
    check: Check,
    /// 手続きが変えてはいけない中身と、その種類。
    fixed: Option<(Vec<u8>, Fixed)>,
    /// 送る間だけの DC か領域。戻れば消す。
    lent: Option<Hgdi>,
}

/// 手続きが変えてはいけない中身の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fixed {
    /// WINDOWPOS。
    Pos,
    /// STYLESTRUCT。
    Style,
    /// 既定の処理が書いた後の UAHMEASUREMENUITEM。
    Measure,
}

/// 送っている途中の列。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sequence {
    steps: VecDeque<Step>,
    done: Done,
    sent: Option<Sent>,
}

const API: &str = "メッセージの列";

/// 列を始める。
///
/// # 契約
/// - 拒む: 段を処理できなければ `End`
/// - 後: スレッドの列の積み重ねに新しい列を積み、送る段で止まるか尽きるまで処理する @test(the_gui_scenario_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を積んで段を処理する途中で止まる @test(an_unmappable_host_failure_stops_the_run)
/// - 順序: 段を積んだ順に処理し、尽きたら続きへ進む @test(the_window_scenario_translated_matches_windows)
pub(crate) fn run(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, steps: Vec<Step>, done: Done) -> Result<Reply, End> {
    ctx.dll_mut().sequences.entry(thread).or_default().push(Sequence { steps: steps.into(), done, sent: None });
    next(ctx, thread)
}

/// 送ったメッセージの手続きが戻った。
///
/// # 契約
/// - 拒む: 送っている列か送った記録が無い、確かめる値が 0、または手続きが WINDOWPOS を書き換えれば `End`
/// - 後: 送った DC を消し、結果を確かめて (消去の印を書き) 次の段を処理する @test(the_gui_scenario_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 送った記録を取り出した後で止まる @test(an_unmappable_host_failure_stops_the_run)
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, ThreadId, u32, &[Vec<u8>]) -> Result<Reply, End>)]
pub(crate) fn returned(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
    let sequence = ctx.dll_mut().sequences.get_mut(&thread).and_then(|stack| stack.last_mut()).ok_or(state("送っている列が無い"))?;
    let sent = sequence.sent.take().ok_or(state("送ったメッセージの記録が無い"))?;
    let first = contents.first().map(Vec::as_slice);
    match sent.check {
        Check::Nothing => {}
        Check::Track(hwnd) => {
            let rect = ctx.dll().placing.get(&hwnd).copied().ok_or(state("移す先の長方形が無い"))?;
            let tracked = first.and_then(|info| super::frame::track(rect, info)).ok_or(state("WM_GETMINMAXINFO の MINMAXINFO"))?;
            ctx.dll_mut().placing.insert(hwnd, tracked);
        }
        Check::CalcSize(hwnd) => {
            let rect = ctx.dll_mut().placing.remove(&hwnd).ok_or(state("移す先の長方形が無い"))?;
            let client: [u8; 16] = first.and_then(|bytes| bytes.get(..16)).and_then(|bytes| bytes.try_into().ok()).ok_or(state("NCCALCSIZE_PARAMS"))?;
            let family = ctx.dll().window(hwnd.0).ok_or(state("移すウィンドウが無い"))?.family;
            let client = super::moving::heard(ctx.dll(), family, super::Rect::from_bytes(client))?;
            super::moving::relocate(ctx.dll_mut(), hwnd, rect, client)?;
        }
        Check::ZeroUnsupported(case) => {
            if result == 0 {
                return Err(unsupported(API, case));
            }
        }
        Check::SamePlace { hwnd, cmd, before } => super::accel::same_place(ctx, hwnd, cmd, before)?,
        Check::Equals(expected) => {
            if result != expected {
                return Err(unsupported(API, User32Case::NonDefaultAnswer));
            }
        }
        Check::Reply(sender) => {
            if !super::msg::queue(ctx.dll_mut(), thread)?.replying.end(Sender::Waiting(sender)) {
                return Err(state("返った手続きの送り手が一番内側の送り手でない"));
            }
            let (user, _, env) = ctx.parts();
            super::sent::answer(user, env, sender, result)?;
        }
        Check::Notify => {
            if !super::msg::queue(ctx.dll_mut(), thread)?.replying.end(Sender::Notify) {
                return Err(state("返った手続きの知らせが一番内側の送り手でない"));
            }
        }
        Check::Erase(hwnd) => {
            if let Some(window) = ctx.dll_mut().windows.get_mut(&hwnd) {
                window.erase = false;
                window.unerased = result == 0;
            }
        }
        Check::Paint { control, part } => {
            let dc = sent.lent.ok_or(state("コントロールを描く DC が無い"))?;
            super::control::repaint::paint(ctx, control, part, dc, Hgdi(result))?;
        }
        Check::Fill { hwnd, dc } => super::control::repaint::fill(ctx, hwnd, Hgdi(dc), Hgdi(result))?,
    }
    // 描く確かめが使い終わってから消す。
    if let Some(dc) = sent.lent {
        super::needs::discard_lent(ctx, dc);
    }
    if let Some((bytes, fixed)) = sent.fixed
        && first.is_none_or(|got| got != bytes.as_slice())
    {
        return Err(match fixed {
            Fixed::Pos => unsupported(API, User32Case::WindowPosRewritten),
            Fixed::Style => unsupported(API, User32Case::StyleStructRewritten),
            Fixed::Measure => unsupported(API, User32Case::UahMeasureChanged),
        });
    }
    next(ctx, thread)
}

/// 次の段を処理する。送る段で止まり、尽きたら続きへ進む。
///
/// # 契約
/// - 拒む: 送っている列が無い、または段を処理できなければ `End`
/// - 後: 送る段で手続きを呼ぶ答えを返す。尽きたら列を降ろして続きへ進む。焦点・効果・最後のエラーの段はその場で処理し、生まれた段を先頭へ戻す
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 段を取り出した後で止まる
/// - 順序: 生まれた段は残りの段の前に、生まれた順に置く
fn next(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId) -> Result<Reply, End> {
    loop {
        let sequence = ctx.dll_mut().sequences.get_mut(&thread).and_then(|stack| stack.last_mut()).ok_or(state("送っている列が無い"))?;
        let Some(step) = sequence.steps.pop_front() else {
            let done = sequence.done;
            ctx.dll_mut().sequences.get_mut(&thread).and_then(Vec::pop);
            return finish(ctx, thread, done);
        };
        let expanded = match step {
            Step::Send(send) => {
                if send.message == input::WM_ACTIVATE && send.wparam == Param::Value(input::WA_INACTIVE)
                    && let Some(window) = ctx.dll_mut().windows.get_mut(&send.hwnd)
                {
                    window.deactivations = window.deactivations.wrapping_add(1);
                }
                let sender = super::sent::sender(&send.check);
                if let Some(sender) = sender {
                    super::msg::queue(ctx.dll_mut(), thread)?.replying.begin(sender);
                }
                if let Some(reply) = send_now(ctx, thread, send)? {
                    return Ok(reply);
                }
                // 宛先が既に無い。答えを待つ送り手は 0 を受け取る。
                if let Some(sender) = sender {
                    if !super::msg::queue(ctx.dll_mut(), thread)?.replying.end(sender) {
                        return Err(state("宛先の無い手続きの送り手が一番内側の送り手でない"));
                    }
                    if let Sender::Waiting(waiting) = sender {
                        let (user, _, env) = ctx.parts();
                        super::sent::answer(user, env, waiting, 0)?;
                    }
                }
                Vec::new()
            }
            Step::Focus(hwnd) => focus(ctx, thread, hwnd)?,
            Step::FocusIfNone(hwnd) => {
                let active = ctx.dll().desktop.activation.active() == Some(hwnd);
                let none = ctx.dll().queues.get(&thread).is_none_or(|queue| queue.focus.is_none());
                if active && none { focus(ctx, thread, hwnd)? } else { Vec::new() }
            }
            Step::Unfocus => unfocus(ctx, thread),
            Step::DropFocus => drop_focus(ctx, thread),
            Step::Effect(effect) => {
                let (user, _, env) = ctx.parts();
                input::apply(user, env, effect)?;
                Vec::new()
            }
            Step::Quiet(hwnd) => {
                super::control::repaint::quiet(ctx, hwnd)?;
                Vec::new()
            }
            Step::Succeed => {
                ctx.set_last_error(crate::win::error::WinError::SUCCESS)?;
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

/// ウィンドウのクライアントの全体 (クライアントの座標)。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ `End`
/// - 後: クライアントの全体 (クライアントの座標)
/// - 失敗: 何も変えない
pub(super) fn window_bounds(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<Area, End> {
    let (width, height) = ctx.dll().window(hwnd.0).ok_or(state("ウィンドウが無い"))?.client.size();
    Ok(Area::at(0, 0, i64::from(width), i64::from(height)))
}

/// 送る間だけのウィンドウの DC (クライアントの全体に描ける。メニューの行のメッセージの UAHMENU の DC)。
///
/// # 契約
/// - 拒む: ウィンドウが無いか、DC を作れなければ `End`
/// - 後: 新しいウィンドウの DC (送り終えたら消す) @test(sake::guests showframed::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — DC を作る途中で止まる
fn send_dc(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<Hgdi, End> {
    let bounds = window_bounds(ctx, hwnd)?;
    super::needs::window_dc(ctx, hwnd, Region::rect(bounds))
}

/// メッセージを送る。宛先が既に無ければ送らない (`None`)。
///
/// # 契約
/// - 拒む: DC を作れない、または送っている列が無ければ `End`
/// - 後: 宛先が無ければ `None`。あれば引数 (DC と WINDOWPOS は用意して) を作り、送った記録を残して手続きを呼ぶ答え
/// - 変える: ctx
/// - 失敗: 変えうる ctx — DC を作った後で止まる
fn send_now(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, send: Send) -> Result<Option<Reply>, End> {
    let Some(window) = ctx.dll().window(send.hwnd.0) else { return Ok(None) };
    let target = window.proc_addr;
    let mut lent = None;
    let mut fixed = None;
    let mut arg = |param: Param, ctx: &mut Ctx<'_, '_, User>| -> Result<Arg, End> {
        Ok(match param {
            Param::Value(value) => Arg::Value(value),
            Param::Pos(value) => {
                fixed = Some((value.bytes(), Fixed::Pos));
                Arg::Block(value.bytes())
            }
            Param::Placed { hwnd, after, flags, since } => {
                let value = super::moving::standing(ctx.dll(), hwnd, after, flags, since)?;
                fixed = Some((value.bytes(), Fixed::Pos));
                Arg::Block(value.bytes())
            }
            Param::Style(styles) => {
                let bytes: Vec<u8> = crate::guest::le_bytes(&styles);
                fixed = Some((bytes.clone(), Fixed::Style));
                Arg::Block(bytes)
            }
            Param::MinMax(hwnd) => {
                let window = ctx.dll().window(hwnd.0).ok_or(state("ウィンドウが無い"))?;
                Arg::Block(super::frame::min_max(super::frame::window_insets(API, window)?))
            }
            Param::CalcSize { hwnd, after, flags } => {
                let window = ctx.dll().window(hwnd.0).ok_or(state("ウィンドウが無い"))?;
                let told = |rect| super::moving::told(ctx.dll(), window.family, rect);
                let rect = told(ctx.dll().placing.get(&hwnd).copied().ok_or(state("移す先の長方形が無い"))?)?;
                let mut bytes: Vec<u8> = [rect, told(window.window)?, told(window.client)?].iter().flat_map(|rect| rect.bytes()).collect();
                bytes.extend_from_slice(&0u32.to_le_bytes());
                bytes.extend_from_slice(&WindowPos { hwnd, after, rect: position(rect), flags }.bytes());
                Arg::Linked { bytes, pointer: CALC_POS, target: CALC_POS.saturating_add(4) }
            }
            Param::MenuInit(hwnd) => {
                let menu = ctx.dll().window(hwnd.0).and_then(|window| window.menu.as_ref()).map(|menu| menu.handle).ok_or(state("メニューの無いウィンドウ"))?;
                let flags = ctx.dll().menus.get(menu).ok_or(state("ウィンドウのメニューが無い"))?.bar.flags();
                let handle = send_dc(ctx, hwnd)?;
                lent = Some(handle);
                Arg::Block(super::menu::Measure::Init { menu, dc: handle, flags }.bytes().0)
            }
            Param::MenuDraw(hwnd) => {
                let handle = send_dc(ctx, hwnd)?;
                lent = Some(handle);
                Arg::Block(super::menu::draw_menu_bytes(ctx, hwnd, handle)?)
            }
            Param::Canvas(control) => {
                let handle = super::control::repaint::canvas(ctx, control)?;
                lent = Some(handle);
                Arg::Value(handle.0)
            }
            Param::MenuItem { hwnd, position } => {
                let handle = send_dc(ctx, hwnd)?;
                lent = Some(handle);
                Arg::Block(super::menu::draw_item_bytes(ctx, hwnd, position, handle)?)
            }
            Param::Measure(measure) => {
                let (bytes, after) = measure.bytes();
                if let Some(after) = after {
                    fixed = Some((after, Fixed::Measure));
                }
                Arg::Block(bytes)
            }
            Param::Chosen(combo) => Arg::Block(super::control::combo::chosen_text(ctx.dll_mut(), combo)?),
            Param::Dc => {
                let update = ctx.dll().window(send.hwnd.0).map_or_default(|window| window.update.clone());
                let system = if update.is_empty() { Region::rect(window_bounds(ctx, send.hwnd)?) } else { update };
                let handle = super::needs::window_dc(ctx, send.hwnd, system)?;
                lent = Some(handle);
                Arg::Value(handle.0)
            }
            Param::Region(region) => {
                lent = Some(region);
                Arg::Value(region.0)
            }
        })
    };
    let wparam = arg(send.wparam, ctx)?;
    let lparam = arg(send.lparam, ctx)?;
    let sequence = ctx.dll_mut().sequences.get_mut(&thread).and_then(|stack| stack.last_mut()).ok_or(state("送っている列が無い"))?;
    sequence.sent = Some(Sent { check: send.check, fixed, lent });
    let args = vec![Arg::Value(send.hwnd.0), Arg::Value(send.message), wparam, lparam];
    Ok(Some(Reply::Call(Callback { target, args, then: Then::Sequence })))
}

/// NCCALCSIZE_PARAMS の lppos の位置 (三つの RECT の後)。
const CALC_POS: usize = 48;

/// 長方形の WINDOWPOS の位置と大きさ (x、y、cx、cy)。
///
/// # 契約
/// - 後: 左上と幅と高さ (飽和する) @test(the_sdlwindow_scenario_translated_matches_windows)
#[must_use]
///
/// 篩型で絞らない: 語はどの値でも (読み書きするか返すだけ)
#[flux_rs::spec(fn(super::Rect) -> [i32; 4])]
pub const fn position(rect: super::Rect) -> [i32; 4] {
    [rect.left, rect.top, rect.right.saturating_sub(rect.left), rect.bottom.saturating_sub(rect.top)]
}

/// フォーカスを `hwnd` へ移す段。
///
/// # 契約
/// - 拒む: 入力文脈を外したウィンドウへの別のウィンドウからの移動、またはキューを作れなければ `End`
/// - 後: 既にそのウィンドウなら何もしない。別のウィンドウにあれば、最後のエラーを 0 にして前のウィンドウへ WM_KILLFOCUS と WM_IME_SETCONTEXT、次のウィンドウへ WM_IME_SETCONTEXT と WM_SETFOCUS を送る段 (Windows 実機 guest/childnest.golden の focus.inner)。無ければ焦点を移し、見えていれば入力文脈の状態の窓を開いたことにし ([`super::Window::ime_status_open`])、最初のダイアログの準備を済ませ ([`super::frame::MetricsOnce::focused`])、WM_IME_SETCONTEXT と WM_SETFOCUS を送る段。imm32 で入力文脈を外したウィンドウは、WM_IME_SETCONTEXT の後で最後のエラーを ERROR_INVALID_HANDLE にし、WM_SETFOCUS の後で 0 にする (Windows 実機 guest/showpopcap.golden: WM_SETFOCUS に入ったときの最後のエラーが 6、次の WM_WINDOWPOSCHANGED では 0) @test(sake::guests showpopcap::the_default_host_matches_windows) @test(sake::guests childnest::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — キューを作った後で止まる
fn focus(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd) -> Result<Vec<Step>, End> {
    super::msg::ensure_queue_in(ctx, thread)?;
    // 借りた欄を読みながら同じ欄へ書くと Flux が止まるので、先に写す。
    let focused = super::msg::queue(ctx.dll_mut(), thread)?.focus;
    match focused {
        Some(current) if current == hwnd => Ok(Vec::new()),
        Some(current) => {
            if super::needs::ime_detached(ctx, hwnd) || super::needs::ime_detached(ctx, current) {
                return Err(unsupported(API, User32Case::FocusDetached));
            }
            super::msg::queue(ctx.dll_mut(), thread)?.focus = Some(hwnd);
            if let Some(window) = ctx.dll_mut().windows.get_mut(&hwnd) {
                window.ime_status_open = false;
            }
            Ok(vec![
                Step::Succeed,
                Step::Send(Send::values(current, WM_KILLFOCUS, hwnd.0, 0)),
                Step::Send(Send::values(current, WM_IME_SETCONTEXT, 0, ISC_SHOWUIALL)),
                Step::Send(Send::values(hwnd, WM_IME_SETCONTEXT, 1, ISC_SHOWUIALL)),
                Step::Send(Send::values(hwnd, WM_SETFOCUS, current.0, 0)),
            ])
        }
        None => {
            super::msg::queue(ctx.dll_mut(), thread)?.focus = Some(hwnd);
            ctx.dll_mut().local.metrics.focused();
            if let Some(window) = ctx.dll_mut().windows.get_mut(&hwnd) {
                window.ime_status_open = window.visible;
            }
            let context = Step::Send(Send::values(hwnd, WM_IME_SETCONTEXT, 1, ISC_SHOWUIALL));
            let set_focus = Step::Send(Send::values(hwnd, WM_SETFOCUS, 0, 0));
            if super::needs::ime_detached(ctx, hwnd) {
                return Ok(vec![context, Step::Error(crate::win::error::WinError::INVALID_HANDLE), set_focus, Step::Succeed]);
            }
            Ok(vec![context, set_focus])
        }
    }
}

/// 活性のウィンドウの中の `hwnd` へフォーカスを移し、前のフォーカスを答える (SetFocus)。
///
/// # 契約
/// - 拒む: 移す段の拒むもの
/// - 後: 前のフォーカス (無ければ 0) を返す、フォーカスを移す列を始める @test(sake::guests childnest::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — キューを作った後で止まる
pub(super) fn refocus(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd) -> Result<Reply, End> {
    let before = ctx.dll().queues.get(&thread).and_then(|queue| queue.focus);
    run(ctx, thread, vec![Step::Focus(hwnd)], Done::Value(before.map_or(0, |before| before.0)))
}

/// フォーカスを外す段 (新しいフォーカスはこのスレッドに無い)。
///
/// # 契約
/// - 後: 焦点があれば外し、WM_KILLFOCUS と WM_IME_SETCONTEXT を送る段。無ければ何もしない
/// - 変える: ctx
fn unfocus(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId) -> Vec<Step> {
    let Some(hwnd) = ctx.dll_mut().queues.get_mut(&thread).and_then(|queue| queue.focus.take()) else { return Vec::new() };
    vec![Step::Send(Send::values(hwnd, WM_KILLFOCUS, 0, 0)), Step::Send(Send::values(hwnd, WM_IME_SETCONTEXT, 0, ISC_SHOWUIALL))]
}

/// フォーカスを WM_KILLFOCUS を送らずに外す段。
///
/// # 契約
/// - 後: フォーカスがあれば外し、WM_IME_SETCONTEXT (0、ISC_SHOWUIALL) の段。無ければ何もしない @test(sake::guests showframed::the_default_host_matches_windows)
/// - 変える: ctx
fn drop_focus(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId) -> Vec<Step> {
    let Some(hwnd) = ctx.dll_mut().queues.get_mut(&thread).and_then(|queue| queue.focus.take()) else { return Vec::new() };
    vec![Step::Send(Send::values(hwnd, WM_IME_SETCONTEXT, 0, ISC_SHOWUIALL))]
}

/// 列を送り終えた。
///
/// # 契約
/// - 拒む: 続きを処理できなければ `End`
/// - 後: 列の続き (値を返す、メッセージを取る、壊す、PAINTSTRUCT を書く、メニューの行を並べる、ダイアログを作る、フォーカスを移す) の答え
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 続きの途中で止まる
fn finish(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, done: Done) -> Result<Reply, End> {
    match done {
        Done::Value(value) => Ok(Reply::Return(value)),
        Done::Retrieve(retrieve) => super::retrieve::retrieve_with(ctx, thread, retrieve),
        Done::Destroy { hwnd, done } => super::destroy::destroy_hidden(ctx, hwnd, done),
        Done::Descendants { hwnd, index, done } => super::destroy::destroy_child(ctx, hwnd, index, done),
        Done::Refocus(hwnd) => refocus(ctx, thread, hwnd),
        Done::BeginPaint(painting) => super::paint::begin_paint_done(ctx, painting),
        Done::MenuBar(placing) => super::menu::placed(ctx, placing),
        Done::ModalBegin(hwnd) => super::dialog::modal::begin(ctx, thread, hwnd),
        Done::Modal(hwnd) => super::dialog::modal::next(ctx, thread, hwnd),
        Done::OpenDialog => super::dialog::owner::open(ctx, thread),
        Done::MenuRect(relaying) => super::menu::rect::relaid(ctx, relaying),
    }
}
