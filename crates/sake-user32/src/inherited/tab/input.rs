//! タブのマウスのボタンとキー: 選び、フォーカス、親への知らせ ([`super`]、決まりは [`sake_user32_core::tab::input`])。
//!
//! Windows 実機 (guest/tabclick.golden):
//! - 左のボタンを押すと、フォーカスを取ってから TCN_SELCHANGING を送り、TRUE が返らなければ選びを替えて、見えるタブは描き直してから
//!   TCN_SELCHANGE を送る。左のボタンが離れると、押した所と関わりなく NM_CLICK。
//! - 右のボタンが離れると NM_RCLICK を送り、TRUE が返らなければ自分へ WM_CONTEXTMENU を送る。
//! - キーは TCN_KEYDOWN を送ってから (答えは見ない)、左ボタンと同じに選びを替える。フォーカスは動かさない。

use sake::end::End;
use sake::guest::{Va, le_bytes};
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::{Hwnd, Lparam, MessageNumber, Wparam};
use sake::win::ctx::Ctx;
use sake_save::Save;
use sake_user32_core::listview::mouse;
use sake_user32_core::tab::input::{self as rules, Headings};

use super::{API, NONE, count, layout, state_of};
use super::super::{Family, Holder, Notice};
use crate::cases::User32Case;
use crate::defproc::def_window_proc_a;
use crate::seq::{self, Check, Done, Effect, Param, Send, Step, Words};
use crate::{Point, User};

const WM_SETFOCUS: u32 = 0x0007;
const WM_KILLFOCUS: u32 = 0x0008;
const WM_CANCELMODE: u32 = 0x001F;
const WM_SETCURSOR: u32 = 0x0020;
const WM_MOUSEACTIVATE: u32 = 0x0021;
const WM_NCHITTEST: u32 = 0x0084;
const WM_KEYUP: u32 = 0x0101;
const WM_CHAR: u32 = 0x0102;
const WM_SYSKEYDOWN: u32 = 0x0104;
const WM_MOUSEMOVE: u32 = 0x0200;
const WM_RBUTTONDBLCLK: u32 = 0x0206;
const WM_MBUTTONDBLCLK: u32 = 0x0209;
const WM_CAPTURECHANGED: u32 = 0x0215;
const WM_MOUSELEAVE: u32 = 0x02A3;
/// HTCLIENT と HTTRANSPARENT。
const HTCLIENT: u32 = 1;
const HTTRANSPARENT: u32 = 0xFFFF_FFFF;
const WM_NOTIFY: u32 = 0x004E;
const WM_CONTEXTMENU: u32 = 0x007B;
const WM_KEYDOWN: u32 = 0x0100;
const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_LBUTTONDBLCLK: u32 = 0x0203;
const WM_RBUTTONDOWN: u32 = 0x0204;
const WM_RBUTTONUP: u32 = 0x0205;
const WM_MBUTTONDOWN: u32 = 0x0207;
const WM_MBUTTONUP: u32 = 0x0208;
const WM_IME_SETCONTEXT: u32 = 0x0281;
const WM_IME_NOTIFY: u32 = 0x0282;
/// TCM_HITTEST と TCM_GETCURFOCUS。
const TCM_HITTEST: u32 = 0x130D;
const TCM_GETCURFOCUS: u32 = 0x132F;
const NM_CLICK: u32 = 0xFFFF_FFFE;
const NM_RCLICK: u32 = 0xFFFF_FFFB;
const TCN_SELCHANGE: u32 = 0xFFFF_FDD9;
const TCN_SELCHANGING: u32 = 0xFFFF_FDD8;
const TCN_KEYDOWN: u32 = 0xFFFF_FDDA;

/// 親の答えを待って進める段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Act {
    /// TCN_KEYDOWN を送り終えた。
    #[save(1)]
    Keyed(#[save(1)] u32),
    /// TCN_SELCHANGING の答えを受けた。
    #[save(2)]
    Choose {
        /// 選ぶ見出し。
        #[save(1)]
        index: u32,
        /// 替える前からの描き残しを、先に描くか。押してフォーカスを取った直後は、替えた後の一度だけ描く。
        #[save(2)]
        flush: bool,
    },
    /// NM_RCLICK の答えを受けた。右のボタンが離れた点。
    #[save(3)]
    RightClicked(#[save(1)] u32),
}

/// 親へ知らせ `code` を送る段。
const fn tell(holder: Holder, code: u32, check: Check) -> Step {
    let note = Notice::Tab { tab: holder.hwnd, code };
    Step::Send(Send { hwnd: holder.parent, message: WM_NOTIFY, wparam: Param::Value(0), lparam: Param::Notice(note), check })
}

/// 段 `act` を次に行う段。
const fn then(holder: Holder, act: Act) -> Step {
    Step::Tab { tab: holder.hwnd, act, answer: 0 }
}

/// 見出しを選ぶ段: 親に TCN_SELCHANGING を問う。`choose` は [`Act::Choose`]。
const fn choosing(holder: Holder, choose: Act) -> [Step; 2] {
    [tell(holder, TCN_SELCHANGING, Check::Answer), then(holder, choose)]
}

/// 選んでいる見出し (無ければ `None`)。
fn selection(user: &mut User, holder: Holder) -> Result<Headings, End> {
    let tab = state_of(user, holder)?;
    let count = count(tab)?;
    Ok(Headings { selected: (tab.selected < count).then_some(tab.selected), count })
}

/// クライアントの点が乗る見出し。
fn hit(ctx: &mut Ctx<'_, '_, User>, holder: Holder, point: Point) -> Result<Option<u32>, End> {
    let (items, _) = layout(ctx, holder)?;
    Ok(rules::hit(&items, point))
}

/// 段を始めて 0 を答える。
fn start(ctx: &mut Ctx<'_, '_, User>, steps: Vec<Step>) -> Result<Reply, End> {
    let thread = ctx.thread();
    seq::run(ctx, thread, steps, Done::Value(0))
}

/// 左のボタンを押した。
fn press(ctx: &mut Ctx<'_, '_, User>, holder: Holder, lparam: u32) -> Result<Reply, End> {
    let position = mouse::position(lparam);
    let hit = hit(ctx, holder, Point { x: i32::from(position.x), y: i32::from(position.y) })?;
    let selected = selection(ctx.dll_mut(), holder)?.selected;
    let done = rules::pressed(holder.style, selected, hit);
    let mut steps = Vec::new();
    if done.focus {
        steps.push(Step::Focus(holder.hwnd));
    }
    match done.select {
        Some(index) => steps.extend(choosing(holder, Act::Choose { index, flush: !done.focus })),
        // 選びを替えないときは、フォーカスの点線をその場で描く。
        None if done.focus => steps.push(Step::Paint(holder.hwnd)),
        None => {}
    }
    start(ctx, steps)
}

/// TCM_HITTEST: TCHITTESTINFO の点の見出しを答え、flags を書く。
fn hit_test(ctx: &mut Ctx<'_, '_, User>, holder: Holder, address: u32) -> Result<Reply, End> {
    let [x, y, _] = match ctx.read_or_raise::<[u32; 3]>(Va::new(address))? {
        Ok(info) => info,
        Err(reply) => return Ok(reply),
    };
    let hit = hit(ctx, holder, Point { x: x.cast_signed(), y: y.cast_signed() })?;
    let (answer, flags) = rules::found(hit);
    Ok(Reply::after(ctx.write_or_raise(Va::new(address.wrapping_add(8)), &le_bytes(&[flags]))?, Reply::Return(answer)))
}

/// 見出しのメッセージ以外の、入力とフォーカスのメッセージ。
///
/// # 契約
/// - 拒む: 測っていないメッセージ、測った形でない見出しか、読み書きできない番地なら `End`
/// - 後: 上の決まりの答えと知らせ @test(sake::guests tabclick::the_default_host_matches_windows)
pub(super) fn message(ctx: &mut Ctx<'_, '_, User>, holder: Holder, args: (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End> {
    let (_, message, wparam, lparam) = args;
    match message.0 {
        WM_LBUTTONDOWN => press(ctx, holder, lparam.0),
        WM_LBUTTONUP => start(ctx, vec![tell(holder, NM_CLICK, Check::Nothing)]),
        WM_RBUTTONUP => start(ctx, vec![tell(holder, NM_RCLICK, Check::Answer), then(holder, Act::RightClicked(lparam.0))]),
        // 見出しの外は、タブの下のウィンドウへ通す。
        WM_NCHITTEST => {
            let client = ctx.dll().window(holder.hwnd.0).ok_or(sake::win::state("ウィンドウが無い"))?.client();
            let at = mouse::position(lparam.0);
            let point = Point { x: i32::from(at.x).saturating_sub(client.left), y: i32::from(at.y).saturating_sub(client.top) };
            Ok(Reply::Return(if hit(ctx, holder, point)?.is_some() { HTCLIENT } else { HTTRANSPARENT }))
        }
        WM_KEYDOWN => {
            let key = Notice::TabKey { tab: holder.hwnd, vk: wparam.0, flags: rules::key_flags(lparam.0) };
            let ask = Step::Send(Send { hwnd: holder.parent, message: WM_NOTIFY, wparam: Param::Value(0), lparam: Param::Notice(key), check: Check::Nothing });
            start(ctx, vec![ask, then(holder, Act::Keyed(wparam.0))])
        }
        TCM_HITTEST => hit_test(ctx, holder, lparam.0),
        TCM_GETCURFOCUS => {
            // 選びが無ければ -1。
            match selection(ctx.dll_mut(), holder)?.selected {
                Some(index) => Ok(Reply::Return(index)),
                None => Ok(Reply::Return(NONE)),
            }
        }
        // フォーカスの点線が出入りするので、見えるタブは描き直しを求める (描くのは後の WM_PAINT)。
        WM_SETFOCUS | WM_KILLFOCUS if holder.visible => start(ctx, vec![Step::Effect(Effect::Invalidate(holder.hwnd))]),
        WM_LBUTTONDBLCLK | WM_RBUTTONDOWN | WM_RBUTTONDBLCLK | WM_MBUTTONDOWN | WM_MBUTTONUP | WM_MBUTTONDBLCLK | WM_MOUSEMOVE | WM_MOUSELEAVE | WM_CAPTURECHANGED | WM_CANCELMODE | WM_KEYUP | WM_CHAR | WM_SYSKEYDOWN | WM_SETFOCUS | WM_KILLFOCUS => Ok(Reply::Return(0)),
        WM_SETCURSOR | WM_MOUSEACTIVATE | WM_CONTEXTMENU | WM_IME_SETCONTEXT | WM_IME_NOTIFY => def_window_proc_a(ctx, args),
        _ => Err(unsupported(API, User32Case::UnmeasuredControlMessage)),
    }
}

/// 親の答え `answer` の後の段。
///
/// # 契約
/// - 拒む: タブの無いウィンドウなら `End`
/// - 後: [`Act`] ごとの次の段 @test(sake::guests tabclick::the_default_host_matches_windows)
pub(crate) fn act(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, act: Act, answer: u32) -> Result<Vec<Step>, End> {
    let holder = super::super::holder(ctx.dll(), API, hwnd.0)?;
    Ok(match act {
        Act::Keyed(vk) => {
            match rules::keyed(vk, selection(ctx.dll_mut(), holder)?) {
                Some(index) => choosing(holder, Act::Choose { index, flush: true }).to_vec(),
                None => Vec::new(),
            }
        }
        Act::Choose { .. } | Act::RightClicked(_) if answer != 0 => Vec::new(),
        Act::Choose { index, flush } => {
            state_of(ctx.dll_mut(), holder)?.selected = index;
            let mut steps = Vec::new();
            // 描き残しがあれば先に描き、選びの変わった見出しを描き直す (まだ描いていないタブは WM_PAINT が二度届く)。
            if holder.visible {
                if flush {
                    steps.push(Step::Paint(hwnd));
                }
                steps.extend([Step::Effect(Effect::Invalidate(hwnd)), Step::Paint(hwnd)]);
            }
            steps.push(tell(holder, TCN_SELCHANGE, Check::Nothing));
            steps
        }
        Act::RightClicked(lparam) => {
            let client = ctx.dll().window(hwnd.0).ok_or(sake::win::state("ウィンドウが無い"))?.client();
            let screen = mouse::on_screen(Point { x: client.left, y: client.top }, mouse::position(lparam));
            let words = Words { message: WM_CONTEXTMENU, wparam: hwnd.0, lparam: crate::input::point_lparam(screen) };
            vec![Step::Send(Send::values(hwnd, words))]
        }
    })
}

/// 知らせの中身 (NMHDR と、TCN_KEYDOWN は詰めた NMTCKEYDOWN の仮想キーと flags)。
///
/// # 契約
/// - 拒む: 子でないウィンドウなら `End`
/// - 後: 親へ送る中身 @test(sake::guests tabclick::the_default_host_matches_windows)
pub(crate) fn note_bytes(user: &User, hwnd: Hwnd, key: Option<(u32, u32)>, code: u32) -> Result<Vec<u8>, End> {
    let window = user.window(hwnd.0).ok_or(sake::win::state("ウィンドウが無い"))?;
    let Family::Child { id, .. } = window.family else {
        return Err(unsupported(API, User32Case::ControlProcOnOtherWindow));
    };
    let mut block = le_bytes(&[hwnd.0, id, code]);
    if let Some((vk, flags)) = key {
        block.extend(vk.to_le_bytes().into_iter().take(2));
        block.extend(flags.to_le_bytes());
    }
    Ok(block)
}

/// TCN_KEYDOWN の中身。
///
/// # 契約
/// - 拒む: [`note_bytes`] の拒むもの
/// - 後: 仮想キー `vk` と `flags` の中身 @test(sake::guests tabclick::the_default_host_matches_windows)
pub(crate) fn key_bytes(user: &User, hwnd: Hwnd, vk: u32, flags: u32) -> Result<Vec<u8>, End> {
    note_bytes(user, hwnd, Some((vk, flags)), TCN_KEYDOWN)
}
