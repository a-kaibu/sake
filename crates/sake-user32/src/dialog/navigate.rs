//! IsDialogMessageA のキーと左のボタン: フォーカスと既定の押しボタンを移し、Enter と Esc を WM_COMMAND にする。
//!
//! Windows 実機 (guest/dlgspy.golden・guest/ctlinput.golden)。符号は WM_GETDLGCODE の答え:
//! - 左のボタン: フォーカスのあるコントロールから押したコントロールへ既定の押しボタンを移してから配る。
//! - キー: フォーカスのコントロールへ、キーと MSG を渡して符号を聞く。Enter は、フォーカスが既定の押しボタンならその WM_COMMAND を、
//!   他は DM_GETDEFID の番号 (無ければ IDOK) の WM_COMMAND を送る。Esc は IDCANCEL の WM_COMMAND を送る。Tab は次の (Shift なら前の)
//!   WS_TABSTOP のコントロールへ、右と下は組の次へ、左と上は組の前へ、フォーカスと既定の押しボタンを移す。矢印では移す先へも
//!   キーと MSG を渡して符号を聞き、移す先が押しボタンなら、移す間だけ BM_SETDONTCLICK を立てる。他のキーは TranslateMessage と配ることをする。
//! - 既定の押しボタンの移し方: 移す先の符号を聞く。元と同じなら、既定でない押しボタンのときだけ DM_GETDEFID を送ってから
//!   BM_SETSTYLE で既定にする。違えば元の
//!   符号も聞き、どちらかが押しボタンなら、移す先から並びを一周して符号を聞き、既定のものを BM_SETSTYLE で既定でなくする。
//!   移す先が既定でない押しボタンだったなら既定にし、他は DM_GETDEFID を送る。

use crate::seq::Words;
use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use kome::ThreadId;

use sake::end::End;
use sake::win::api::{TRUE, unsupported};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use crate::User;
use sake::win::{Reply, state};
use super::super::control::WM_GETDLGCODE;
use super::super::control::button::{BM_SETDONTCLICK, BM_SETSTYLE, VK_SPACE};
use super::super::accel::WM_COMMAND;
use super::super::family::{Family, WS_DISABLED};
use sake_user32_core::keys::VK_SHIFT;
use super::super::seq::{self, Check, Done, Param, Send, Step};
use super::super::{Hwnd, Message};
use super::{DM_GETDEFID, WS_TABSTOP};

/// WS_GROUP。
const WS_GROUP: u32 = 0x0002_0000;
/// DLGC_WANTARROWS。
const DLGC_WANTARROWS: u32 = 0x0001;
/// DLGC_WANTTAB。
const DLGC_WANTTAB: u32 = 0x0002;
/// DLGC_WANTALLKEYS (WM_GETDLGCODE に MSG を渡したときは DLGC_WANTMESSAGE)。
const DLGC_WANTALLKEYS: u32 = 0x0004;
/// DLGC_HASSETSEL。
const DLGC_HASSETSEL: u32 = 0x0008;
/// DLGC_DEFPUSHBUTTON。
const DLGC_DEFPUSHBUTTON: u32 = 0x0010;
/// DLGC_UNDEFPUSHBUTTON。
const DLGC_UNDEFPUSHBUTTON: u32 = 0x0020;
/// DLGC_RADIOBUTTON。
const DLGC_RADIOBUTTON: u32 = 0x0040;
/// DLGC_WANTCHARS。
const DLGC_WANTCHARS: u32 = 0x0080;
/// DLGC_BUTTON。
const DLGC_BUTTON: u32 = 0x2000;
/// DLGC_STATIC: 静的なコントロール。矢印ではフォーカスを移さない。
const DLGC_STATIC: u32 = 0x0100;
/// 押しボタンの符号。
const PUSH: u32 = DLGC_DEFPUSHBUTTON | DLGC_UNDEFPUSHBUTTON;
/// BS_PUSHBUTTON と BS_DEFPUSHBUTTON。
const PLAIN: u32 = 0;
const DEFAULT: u32 = 1;
/// IDOK と IDCANCEL。
const IDOK: u32 = 1;
const IDCANCEL: u32 = 2;
/// 止めたときの名前。
const API: &str = "IsDialogMessageA";

/// 並びを進む向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Way {
    /// 次へ。
    Next,
    /// 前へ。
    Previous,
}

/// IsDialogMessageA が自分で扱うキー。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Key {
    /// Enter。
    Enter,
    /// Esc。
    Escape,
    /// Tab (向きは Shift で決まる)。
    Tab,
    /// 矢印。
    Arrow(Way),
    /// 他のキー。
    Other,
}

/// 仮想キー `vk` の、IsDialogMessageA の扱い。
///
/// # 契約
/// - 後: 9 は Tab、0x0D は Enter、0x1B は Esc、0x25 (左) と 0x26 (上) は前への矢印、0x27 (右) と 0x28 (下) は次への矢印、他は [`Key::Other`] @kani(user_dialog_keys)
///
/// 篩型で絞らない: キーはどの値でも (表を引くだけ)
#[must_use]
pub(super) const fn key(vk: u32) -> Key {
    match vk {
        0x09 => Key::Tab,
        0x0D => Key::Enter,
        0x1B => Key::Escape,
        0x25 | 0x26 => Key::Arrow(Way::Previous),
        0x27 | 0x28 => Key::Arrow(Way::Next),
        _ => Key::Other,
    }
}

/// 符号 `code` のコントロールが、キー `key` を自分で受けるか (受けるなら、扱わずに配る)。
///
/// # 契約
/// - 後: DLGC_WANTALLKEYS なら真。Tab は DLGC_WANTTAB、矢印は DLGC_WANTARROWS でも真 @kani(user_dialog_keys)
///
/// 篩型で絞らない: 符号はどの値でも (ビットを見るだけ)
#[must_use]
pub(super) const fn wanted(code: u32, key: Key) -> bool {
    let own = match key {
        Key::Tab => DLGC_WANTTAB,
        Key::Arrow(_) => DLGC_WANTARROWS,
        Key::Enter | Key::Escape | Key::Other => 0,
    };
    code & (DLGC_WANTALLKEYS | own) != 0
}

/// 並びの一つの、行き先を探すのに見るもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Stop {
    /// 様式。
    pub(super) style: u32,
    /// 見えて使えるか。
    pub(super) open: bool,
}

/// `at` から `way` へ一つ進んだ位置 (`len` 個の並びを巡る)。
///
/// # 契約
/// - 拒む: 空の並びなら 0
/// - 後: 次か前の位置。端は反対の端へ巡る @kani(user_dialog_walks)
///
/// 篩型で絞らない: 位置はどの値でも (並びの外なら端へ巡る)
#[must_use]
fn step(at: usize, len: usize, way: Way) -> usize {
    match way {
        Way::Next => {
            let next = at.saturating_add(1);
            if next < len { next } else { 0 }
        }
        Way::Previous => at.checked_sub(1).absent(Absent::PastEnd, len.saturating_sub(1)),
    }
}

/// 並び `stops` の `at` から `way` へ進んで、初めの見えて使える WS_TABSTOP の位置。
///
/// # 契約
/// - 拒む: 他に無ければ `at`
/// - 後: 一周する間の初めの見えて使える WS_TABSTOP の位置 @kani(user_dialog_walks) @test(sake::guests dlgspy::the_default_host_matches_windows)
///
/// 篩型で絞らない: 並びはどの長さでも (一周で終わる)
#[must_use]
pub(super) fn next_tab(stops: &[Stop], at: usize, way: Way) -> usize {
    let mut place = at;
    for _ in 0..stops.len() {
        place = step(place, stops.len(), way);
        if place != at && stops.get(place).is_some_and(|stop| stop.open && stop.style & WS_TABSTOP != 0) {
            return place;
        }
    }
    at
}

/// 並び `stops` の `at` から、組の中で `way` へ一つ進んだ位置。組は WS_GROUP の子から次の WS_GROUP の子の前までで、並びの端を
/// またぐ (Windows 実機 guest/dlgspy.golden の down.wrap・up.wrap: 並びの初めの WS_GROUP の無い子は、最後の組の終わり)。
///
/// # 契約
/// - 後: 進む先が組の中ならそこ。組を出るなら、次へは組の初めの WS_GROUP の子、前へは組の終わりの子。WS_GROUP が並びに無ければ巡るだけ @kani(user_dialog_walks) @test(sake::guests dlgspy::the_default_host_matches_windows)
///
/// 篩型で絞らない: 並びはどの長さでも (一周で終わる)
#[must_use]
fn beside(stops: &[Stop], at: usize, way: Way) -> usize {
    let leads = |place: usize| stops.get(place).is_some_and(|stop| stop.style & WS_GROUP != 0);
    let near = step(at, stops.len(), way);
    // 組を出るのは、次へ進んで WS_GROUP の子に着くときと、WS_GROUP の子から前へ進むとき。
    let (leaves, back) = match way {
        Way::Next => (leads(near), Way::Previous),
        Way::Previous => (leads(at), Way::Next),
    };
    if !leaves {
        return near;
    }
    let mut place = at;
    for _ in 0..stops.len() {
        let beyond = step(place, stops.len(), back);
        let edge = match way {
            Way::Next => leads(place),
            Way::Previous => leads(beyond),
        };
        if edge {
            return place;
        }
        place = beyond;
    }
    place
}

/// 並び `stops` の `at` の組の中で、`way` へ進んで初めの見えて使えるものの位置。
///
/// # 契約
/// - 拒む: 組に他に無ければ `at`
/// - 後: 組を一周する間の初めの見えて使えるものの位置 @kani(user_dialog_walks) @test(sake::guests dlgspy::the_default_host_matches_windows)
///
/// 篩型で絞らない: 並びはどの長さでも (一周で終わる)
#[must_use]
pub(super) fn next_in_group(stops: &[Stop], at: usize, way: Way) -> usize {
    let mut place = at;
    for _ in 0..stops.len() {
        place = beside(stops, place, way);
        if place == at || stops.get(place).is_some_and(|stop| stop.open) {
            return place;
        }
    }
    at
}

/// 一つのメッセージの、扱いの途中の情報。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Input {
    /// ダイアログ。
    #[save(1)]
    dialog: Hwnd,
    /// メッセージ。
    #[save(2)]
    message: Message,
    /// ゲストの MSG の番地 (WM_GETDLGCODE の lParam)。
    #[save(3)]
    msg: u32,
}

/// 既定の押しボタンの移し先。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Shift {
    /// ダイアログ。
    #[save(1)]
    dialog: Hwnd,
    /// フォーカスのあったコントロール。
    #[save(2)]
    from: Hwnd,
    /// 移す先。
    #[save(3)]
    to: Hwnd,
}

/// 前の段の答えを見て決まる段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Act {
    /// フォーカスのコントロールの、キーを渡した符号。
    #[save(1)]
    Pressed(#[save(1)] Input),
    /// Enter のときの、フォーカスのコントロールの符号。
    #[save(2)]
    Entered(#[save(1)] Input),
    /// Enter のときの、DM_GETDEFID の答え。
    #[save(3)]
    Chosen(#[save(1)] Hwnd),
    /// Tab の移す先の符号。
    #[save(4)]
    Tabbed(#[save(1)] Shift),
    /// 矢印の移す先の、キーを渡した符号。
    #[save(5)]
    Arrowed(#[save(1)] Shift),
    /// 矢印の移す先の符号。
    #[save(6)]
    Entering {
        /// 移し先。
        #[save(1)]
        shift: Shift,
        /// BM_SETDONTCLICK を立てたか。
        #[save(2)]
        quiet: bool,
    },
    /// 既定を移す先の符号。
    #[save(7)]
    To(#[save(1)] Shift),
    /// 既定を移す元の符号 (`code` は移す先の符号)。
    #[save(8)]
    From {
        /// 移し先。
        #[save(1)]
        shift: Shift,
        /// 移す先の符号。
        #[save(2)]
        code: u32,
    },
    /// 一周の途中のコントロールの符号。
    #[save(9)]
    Strip(#[save(1)] Hwnd),
    /// スペースの文字の宛先の、キーを渡した符号。
    #[save(10)]
    Typed,
    /// 移した後の DM_GETDEFID の答え。
    #[save(11)]
    Settled,
    /// 一行の Edit への文字の宛先の、文字を渡した符号。
    #[save(12)]
    Lettered(#[save(1)] Input),
    /// DM_SETDEFID の移す先の符号。
    #[save(13)]
    Retarget {
        /// 送り先のダイアログ。
        #[save(1)]
        dialog: Hwnd,
        /// 移す先。
        #[save(2)]
        to: Hwnd,
        /// 置く番号。
        #[save(3)]
        id: u32,
    },
    /// DM_SETDEFID の元の、一周の後の符号。
    #[save(14)]
    Restore(#[save(1)] Hwnd),
    /// DM_SETDEFID の元の符号。
    #[save(15)]
    Walk {
        /// 移す先。
        #[save(1)]
        target: super::default_id::Target,
        /// 元。
        #[save(2)]
        old: Hwnd,
    },
}

/// `hwnd` へ値の引数で送り、答えを覚える段。
///
/// # 契約
/// - 後: 答えを次の [`Step::Dialog`] へ渡す送る段 @test(sake::guests dlgspy::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号と引数はどの値でも (写すだけ)
pub(super) const fn ask(hwnd: Hwnd, message: u32, wparam: u32, lparam: u32) -> Step {
    Step::Send(Send { hwnd, message, wparam: Param::Value(wparam), lparam: Param::Value(lparam), check: Check::Answer })
}

/// [`ask`] の答えで進む段。
///
/// # 契約
/// - 後: 答えを受けるまで 0 の、`act` へ進む段 @test(sake::guests dlgspy::the_default_host_matches_windows)
pub(super) const fn follow(act: Act) -> Step {
    Step::Dialog { act, answer: 0 }
}

/// メッセージをその宛先へ配る段。
///
/// # 契約
/// - 後: 宛先へメッセージを送る段 @test(sake::guests dlgspy::the_default_host_matches_windows)
const fn dispatch(message: Message) -> Step {
    Step::tell(Hwnd(message.hwnd), Words { message: message.message, wparam: message.wparam, lparam: message.lparam })
}

/// 既定の押しボタンを移す段。
///
/// # 契約
/// - 後: 移す先の符号を聞き、[`Act::To`] へ進む段 @test(sake::guests dlgspy::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (写すだけ)
const fn shift_steps(shift: Shift) -> [Step; 2] {
    [ask(shift.to, WM_GETDLGCODE, 0, 0), follow(Act::To(shift))]
}

/// ダイアログの直の子を `from` から一周して、既定の押しボタンを既定でなくする段。
///
/// # 契約
/// - 後: 子ごとに符号を聞いて [`Act::Strip`] へ進む段 (`from` が子でなければ並びの初めから) @test(sake::guests dlgspy::the_default_host_matches_windows)
fn strip_steps(user: &User, dialog: Hwnd, from: Hwnd) -> Vec<Step> {
    let children = user.window(dialog.0).map(|window| window.children.clone()).absent_default(Absent::NotFound);
    let first = children.iter().position(|child| *child == from).absent(Absent::NotFound, 0);
    let mut steps = Vec::new();
    for child in children.iter().skip(first).chain(children.iter().take(first)) {
        steps.push(ask(*child, WM_GETDLGCODE, 0, 0));
        steps.push(follow(Act::Strip(*child)));
    }
    steps
}

/// ダイアログ `dialog` が活性でなくなるときの段 (DefDlgProcA の WM_ACTIVATE): フォーカスのある子から一周して、既定の押しボタンを既定で
/// なくする (guest/dlgspy.golden の終わり)。
///
/// # 契約
/// - 後: スレッドのフォーカスが直の子にあれば、既定の押しボタンを既定でなくする段。他は空 @test(sake::guests dlgspy::the_default_host_matches_windows)
pub(super) fn left_steps(user: &User, thread: ThreadId, dialog: Hwnd) -> Vec<Step> {
    match user.queues.get(&thread).and_then(|queue| queue.focus.hwnd()) {
        Some(focus) if user.parent_of(focus) == Some(dialog) => strip_steps(user, dialog, focus),
        Some(_) | None => Vec::new(),
    }
}

/// 左のボタンを押したメッセージ。
///
/// # 契約
/// - 拒む: スレッドにフォーカスが無いなら `End`。[`seq::run`] の拒むもの
/// - 後: 既定の押しボタンを移してから配り、TRUE を返す @test(sake::guests dlgspy::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始めた後で止まる
pub(super) fn clicked(ctx: &mut Ctx<'_, '_, User>, dialog: Hwnd, message: Message) -> Result<Reply, End> {
    let thread = ctx.at().thread;
    let from = ctx.dll().queues.get(&thread).and_then(|queue| queue.focus.hwnd()).ok_or(unsupported(API, User32Case::DialogWithoutFocus))?;
    let mut steps = shift_steps(Shift { dialog, from, to: Hwnd(message.hwnd) }).to_vec();
    steps.push(dispatch(message));
    seq::run(ctx, thread, steps, Done::Value(TRUE))
}

/// キーを押したメッセージ。`msg` はゲストの MSG の番地。
///
/// # 契約
/// - 拒む: 宛先がダイアログの直の子でなければ `End`。[`seq::run`] の拒むもの
/// - 後: フォーカスのコントロールの符号を聞いてキーを扱い、TRUE を返す @test(sake::guests dlgspy::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始めた後で止まる
///
/// 篩型で絞らない: 番地はどの値でも (写すだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Message, u32) -> Result<Reply, End>)]
pub(super) fn pressed(ctx: &mut Ctx<'_, '_, User>, dialog: Hwnd, message: Message, msg: u32) -> Result<Reply, End> {
    let thread = ctx.at().thread;
    let focus = Hwnd(message.hwnd);
    if ctx.dll().parent_of(focus) != Some(dialog) {
        return Err(unsupported(API, User32Case::DialogKeyOutsideControl));
    }
    let steps = vec![ask(focus, WM_GETDLGCODE, message.wparam, msg), follow(Act::Pressed(Input { dialog, message, msg }))];
    seq::run(ctx, thread, steps, Done::Value(TRUE))
}

/// 文字のメッセージ。`msg` はゲストの MSG の番地。
///
/// # 契約
/// - 拒む: コンボボックスの外の一行の Edit ([`crate::control::paint::plain_edit`]) でない宛先への、スペースでない文字なら `End`。[`seq::run`] の拒むもの
/// - 後: 宛先の符号を聞き、Edit なら配り、文字を受けないボタンへのスペースなら捨てて、TRUE を返す @test(sake::guests dlgspy::the_default_host_matches_windows) @test(sake::guests editline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始めた後で止まる
///
/// 篩型で絞らない: 番地はどの値でも (写すだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Message, u32) -> Result<Reply, End>)]
pub(super) fn typed(ctx: &mut Ctx<'_, '_, User>, dialog: Hwnd, message: Message, msg: u32) -> Result<Reply, End> {
    let target = Hwnd(message.hwnd);
    let edit = ctx.dll().window(message.hwnd).is_some_and(|window| matches!(&window.role, crate::Role::Control(control) if crate::control::paint::plain_edit(&control.kind, window.style, window.ex_style)));
    let next = if edit {
        Act::Lettered(Input { dialog, message, msg })
    } else if message.wparam == VK_SPACE {
        Act::Typed
    } else {
        return Err(unsupported(API, User32Case::DialogInputMessage));
    };
    let thread = ctx.at().thread;
    seq::run(ctx, thread, vec![ask(target, WM_GETDLGCODE, message.wparam, msg), follow(next)], Done::Value(TRUE))
}

/// ダイアログ `dialog` の直の子と、その中の `focus` の位置。
fn stops(user: &User, dialog: Hwnd, focus: Hwnd) -> Result<(Vec<Hwnd>, Vec<Stop>, usize), End> {
    let children = user.window(dialog.0).ok_or(state("ダイアログが無い"))?.children.clone();
    let at = children.iter().position(|child| *child == focus).ok_or(state("ダイアログの子でないフォーカス"))?;
    let stops = children.iter().filter_map(|child| user.window(child.0)).map(|window| Stop { style: window.style, open: window.visible() && window.style & WS_DISABLED == 0 }).collect();
    Ok((children, stops, at))
}

/// 番号 `id` の WM_COMMAND を送る段 (その番号の子があれば lParam に入れる)。
///
/// # 契約
/// - 拒む: その番号の子が WS_DISABLED なら `End`
/// - 後: ダイアログへの WM_COMMAND (番号、子か NULL) の段 @test(sake::guests dlgspy::the_default_host_matches_windows) @test(sake::guests ctlinput::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
fn command(user: &User, dialog: Hwnd, id: u32) -> Result<Vec<Step>, End> {
    let child = super::child_by_id(user, dialog, id);
    if child.and_then(|child| user.window(child.0)).is_some_and(|window| window.style & WS_DISABLED != 0) {
        return Err(unsupported(API, User32Case::DisabledDialogCommand));
    }
    Ok(vec![Step::tell(dialog, Words { message: WM_COMMAND, wparam: id, lparam: child.map(|child| child.0).absent(Absent::NotFound, 0) })])
}

/// 前の段の答え `answer` を見て、続きの段を決める。
///
/// # 契約
/// - 拒む: DM_GETDEFID の 0 でない答え、EM_SETSEL の要る移す先、ラジオボタンへの矢印、使えない番号の WM_COMMAND なら `End`
/// - 後: モジュールの説明の順の、次の段 @test(sake::guests dlgspy::the_default_host_matches_windows) @test(sake::guests ctlinput::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — WM_CHAR を積む途中で止まる
///
/// 篩型で絞らない: 答えはどの値でも (ビットを見るだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Act, u32) -> Result<Vec<Step>, End>)]
pub(crate) fn act(ctx: &mut Ctx<'_, '_, User>, act: Act, answer: u32) -> Result<Vec<Step>, End> {
    match act {
        Act::Pressed(input) => pressed_with(ctx, input, answer),
        Act::Lettered(input) => {
            if answer & DLGC_WANTCHARS == 0 {
                return Err(unsupported(API, User32Case::DialogInputMessage));
            }
            Ok(vec![dispatch(input.message)])
        }
        Act::Entered(input) => {
            let focus = Hwnd(input.message.hwnd);
            if answer & DLGC_DEFPUSHBUTTON != 0 {
                let Some(Family::Child { id, .. }) = ctx.dll().window(focus.0).map(|window| window.family) else { return Ok(Vec::new()) };
                return Ok(vec![Step::tell(input.dialog, Words { message: WM_COMMAND, wparam: id & 0xFFFF, lparam: focus.0 })]);
            }
            Ok(vec![ask(input.dialog, DM_GETDEFID, 0, 0), follow(Act::Chosen(input.dialog))])
        }
        Act::Chosen(dialog) => {
            if answer != 0 {
                return Err(unsupported(API, User32Case::DialogDefaultId));
            }
            command(ctx.dll(), dialog, IDOK)
        }
        Act::Tabbed(shift) => {
            selectable(answer)?;
            let [code, to] = shift_steps(shift);
            Ok(vec![Step::Focus(shift.to), code, to])
        }
        Act::Arrowed(shift) => {
            if answer & DLGC_RADIOBUTTON != 0 {
                return Err(unsupported(API, User32Case::DialogArrowToRadio));
            }
            if answer & DLGC_STATIC != 0 {
                return Ok(Vec::new());
            }
            let quiet = answer & PUSH != 0;
            let mut steps = if quiet { vec![Step::tell(shift.to, Words { message: BM_SETDONTCLICK, wparam: 1, lparam: 0 })] } else { Vec::new() };
            steps.extend([ask(shift.to, WM_GETDLGCODE, 0, 0), follow(Act::Entering { shift, quiet })]);
            Ok(steps)
        }
        Act::Entering { shift, quiet } => {
            selectable(answer)?;
            let [code, to] = shift_steps(shift);
            let mut steps = vec![Step::Focus(shift.to)];
            if quiet {
                steps.push(Step::tell(shift.to, Words { message: BM_SETDONTCLICK, wparam: 0, lparam: 0 }));
            }
            steps.extend([code, to]);
            Ok(steps)
        }
        Act::To(shift) => {
            if shift.from == shift.to {
                if answer & DLGC_UNDEFPUSHBUTTON == 0 {
                    return Ok(Vec::new());
                }
                return Ok(vec![ask(shift.dialog, DM_GETDEFID, 0, 0), follow(Act::Settled), Step::tell(shift.to, Words { message: BM_SETSTYLE, wparam: DEFAULT, lparam: 1 })]);
            }
            Ok(vec![ask(shift.from, WM_GETDLGCODE, 0, 0), follow(Act::From { shift, code: answer })])
        }
        Act::From { shift, code } => {
            let mut steps = if (answer | code) & PUSH != 0 { strip_steps(ctx.dll(), shift.dialog, shift.to) } else { Vec::new() };
            if code & DLGC_UNDEFPUSHBUTTON != 0 {
                steps.push(Step::tell(shift.to, Words { message: BM_SETSTYLE, wparam: DEFAULT, lparam: 1 }));
            } else {
                steps.push(ask(shift.dialog, DM_GETDEFID, 0, 0));
                steps.push(follow(Act::Settled));
            }
            Ok(steps)
        }
        Act::Strip(child) => Ok(if answer & DLGC_DEFPUSHBUTTON != 0 { vec![Step::tell(child, Words { message: BM_SETSTYLE, wparam: PLAIN, lparam: 1 })] } else { Vec::new() }),
        Act::Retarget { dialog, to, id } => super::default_id::moved(ctx, dialog, id, Some((to, answer))),
        Act::Walk { target, old } => super::default_id::walked(ctx.dll(), target, Some((old, answer))),
        Act::Restore(old) => Ok(super::default_id::restored(old, answer)),
        Act::Typed => {
            if answer & DLGC_BUTTON == 0 || answer & DLGC_WANTCHARS != 0 {
                return Err(unsupported(API, User32Case::DialogInputMessage));
            }
            Ok(Vec::new())
        }
        Act::Settled => {
            if answer != 0 {
                return Err(unsupported(API, User32Case::DialogDefaultId));
            }
            Ok(Vec::new())
        }
    }
}

/// フォーカスを移す先の符号 `code` が、中の文字を選ばないものか。
fn selectable(code: u32) -> Result<(), End> {
    if code & DLGC_HASSETSEL != 0 { Err(unsupported(API, User32Case::DialogFocusSelectsText)) } else { Ok(()) }
}

/// フォーカスのコントロールの符号 `code` を受けて、押したキーを扱う。
///
/// # 契約
/// - 拒む: [`command`] と TranslateMessage の拒むもの
/// - 後: 受けると答えたコントロールと他のキーは、TranslateMessage をして配る段。他は Enter・Esc・Tab・矢印の段 @test(sake::guests dlgspy::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — WM_CHAR を積む途中で止まる
///
/// 篩型で絞らない: 符号はどの値でも (ビットを見るだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Input, u32) -> Result<Vec<Step>, End>)]
fn pressed_with(ctx: &mut Ctx<'_, '_, User>, input: Input, code: u32) -> Result<Vec<Step>, End> {
    let Input { dialog, message, msg } = input;
    let focus = Hwnd(message.hwnd);
    let kind = key(message.wparam);
    if wanted(code, kind) || kind == Key::Other {
        super::super::input::api::translate(ctx, message)?;
        return Ok(vec![dispatch(message)]);
    }
    match kind {
        Key::Other => Ok(Vec::new()),
        Key::Enter => Ok(vec![ask(focus, WM_GETDLGCODE, 0, 0), follow(Act::Entered(input))]),
        Key::Escape => command(ctx.dll(), dialog, IDCANCEL),
        Key::Tab => {
            let thread = ctx.at().thread;
            let back = ctx.dll().queues.get(&thread).is_some_and(|queue| queue.keys.down(VK_SHIFT));
            let (children, stops, at) = stops(ctx.dll(), dialog, focus)?;
            let to = children.get(next_tab(&stops, at, if back { Way::Previous } else { Way::Next })).copied().absent(Absent::NotFound, focus);
            Ok(vec![ask(to, WM_GETDLGCODE, 0, 0), follow(Act::Tabbed(Shift { dialog, from: focus, to }))])
        }
        Key::Arrow(way) => {
            let (children, stops, at) = stops(ctx.dll(), dialog, focus)?;
            let to = children.get(next_in_group(&stops, at, way)).copied().absent(Absent::NotFound, focus);
            if to == focus {
                return Ok(Vec::new());
            }
            Ok(vec![ask(to, WM_GETDLGCODE, message.wparam, msg), follow(Act::Arrowed(Shift { dialog, from: focus, to }))])
        }
    }
}
