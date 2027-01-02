//! ウィンドウのメッセージと、木の寸法と並びを答える TVM_*。

use sake_winapi::step::Step;

use super::super::metrics::Client;
use super::super::{Declared, ItemId, Tree};
use super::{After, Call, Forward, Control, Facts, Message, Next, Running, Stepped, View, client, done, held, items, measured, notify, refused};
use crate::cases::Comctl32Case;

/// ウィンドウのメッセージ。
const VK_MENU: u32 = 0x12;
const VK_F10: u32 = 0x79;

mod wm {
    pub const CREATE: u32 = 0x0001;
    pub const DESTROY: u32 = 0x0002;
    pub const MOVE: u32 = 0x0003;
    pub const SIZE: u32 = 0x0005;
    pub const SET_FOCUS: u32 = 0x0007;
    pub const KILL_FOCUS: u32 = 0x0008;
    pub const SHOW_WINDOW: u32 = 0x0018;
    pub const GET_TEXT: u32 = 0x000D;
    pub const GET_TEXT_LENGTH: u32 = 0x000E;
    pub const SET_FONT: u32 = 0x0030;
    pub const GET_FONT: u32 = 0x0031;
    pub const WINDOW_POS_CHANGING: u32 = 0x0046;
    pub const WINDOW_POS_CHANGED: u32 = 0x0047;
    pub const STYLE_CHANGING: u32 = 0x007C;
    pub const STYLE_CHANGED: u32 = 0x007D;
    pub const NC_CREATE: u32 = 0x0081;
    pub const NC_DESTROY: u32 = 0x0082;
    pub const NC_CALC_SIZE: u32 = 0x0083;
    pub const NC_PAINT: u32 = 0x0085;
    pub const GET_DLG_CODE: u32 = 0x0087;
    pub const UAH_DESTROY_WINDOW: u32 = 0x0090;
    pub const KEY_DOWN: u32 = 0x0100;
    pub const KEY_UP: u32 = 0x0101;
    pub const CHAR: u32 = 0x0102;
    /// WM_SYSKEYDOWN。
    pub const SYS_KEY_DOWN: u32 = 0x0104;
    /// WM_SYSKEYUP。
    pub const SYS_KEY_UP: u32 = 0x0105;
    /// WM_UPDATEUISTATE。
    pub const UPDATE_UI_STATE: u32 = 0x0128;
    /// WM_QUERYUISTATE。
    pub const QUERY_UI_STATE: u32 = 0x0129;
    pub const NOTIFY_FORMAT: u32 = 0x0055;
    pub const IME_SET_CONTEXT: u32 = 0x0281;
    pub const IME_NOTIFY: u32 = 0x0282;
    pub const SET_CURSOR: u32 = 0x0020;
    pub const MOUSE_ACTIVATE: u32 = 0x0021;
    pub const NC_HIT_TEST: u32 = 0x0084;
    pub const CONTEXT_MENU: u32 = 0x007B;
    pub const MOUSE_MOVE: u32 = 0x0200;
    pub const LEFT_UP: u32 = 0x0202;
    pub const RIGHT_UP: u32 = 0x0205;
    pub const MIDDLE_DOWN: u32 = 0x0207;
    pub const MIDDLE_UP: u32 = 0x0208;
    pub const CAPTURE_CHANGED: u32 = 0x0215;
    pub const HSCROLL: u32 = 0x0114;
    pub const VSCROLL: u32 = 0x0115;
    pub const MOUSE_WHEEL: u32 = 0x020A;
}

/// NF_QUERY と NFR_ANSI。
const NF_QUERY: u32 = 3;
const NFR_ANSI: u32 = 1;
/// TVS_DISABLEDRAGDROP。
const TVS_DISABLEDRAGDROP: u32 = 0x0010;
/// TVS_NONEVENHEIGHT。
const TVS_NONEVENHEIGHT: u32 = 0x4000;
/// DLGC_WANTARROWS | DLGC_WANTCHARS。
const DLG_CODE: u32 = 0x0081;
/// 受け付ける TVS_* の様式。
const TVS_HASBUTTONS: u32 = 0x0001;
const TVS_HASLINES: u32 = 0x0002;
const TVS_LINESATROOT: u32 = 0x0004;
const TVS_SHOWSELALWAYS: u32 = 0x0020;
/// WS_VSCROLL。
const WS_VSCROLL: u32 = 0x0020_0000;
/// TVM_* の先頭 (TV_FIRST) と最後。
const TV_FIRST: u32 = 0x1100;
const TV_LAST: u32 = 0x1140;

/// 縦のスクロールバーの有る無しを行の数に合わせる頼み。合っていれば `None`。横にはみ出る名前は測っていない。
fn scrollbar(control: &Control, hwnd: sake_winapi::args::Hwnd, facts: Facts) -> Result<Option<Call>, sake_winapi::step::Halt> {
    let rows = control.tree.rows();
    let needed = rows.len() > control.tree.page(client(facts));
    for row in &rows {
        let Some(node) = control.tree.node(*row) else {
            return refused(Comctl32Case::TreeMissing);
        };
        if control.tree.text_left(*row).saturating_add(node.content.width) > facts.client.width {
            return refused(Comctl32Case::TreeWidth);
        }
    }
    Ok((needed != (facts.style & WS_VSCROLL != 0)).then_some(Call::Scrollbar { hwnd, shown: needed }))
}

/// 変化の後の後始末: 縦のスクロールバーを合わせてから `value` を答える。
pub(super) fn finish(control: &Control, hwnd: sake_winapi::args::Hwnd, facts: Facts, value: u32) -> Stepped {
    match scrollbar(control, hwnd, facts)? {
        Some(call) => Ok(Step::Ask(call, Next::Answer(hwnd, value))),
        None => done(value),
    }
}

/// 後始末の後で焦点を移して 0 を答える。
pub(super) fn finish_focusing(control: &Control, hwnd: sake_winapi::args::Hwnd, facts: Facts) -> Stepped {
    match scrollbar(control, hwnd, facts)? {
        Some(call) => Ok(Step::Ask(call, Next::Focusing(hwnd))),
        None => Ok(Step::Ask(Call::Focus(hwnd), Next::Answer(hwnd, 0))),
    }
}

/// 後始末の後で親へキーの操作を知らせて 0 を答える。
pub(super) fn finish_cued(control: &Control, hwnd: sake_winapi::args::Hwnd, facts: Facts) -> Stepped {
    match scrollbar(control, hwnd, facts)? {
        Some(call) => Ok(Step::Ask(call, Next::Cue(hwnd))),
        None => Ok(Step::Ask(notify::cued(control.parent), Next::Answer(hwnd, 0))),
    }
}

/// メッセージ `message` を扱う。
pub(super) fn handle(state: View<'_>, message: Message, facts: Facts) -> Stepped {
    let Message { hwnd, message: number, wparam, lparam, .. } = message;
    match number {
        wm::CREATE => return create(state, message, facts),
        wm::NC_CREATE | wm::NC_CALC_SIZE | wm::NC_PAINT | wm::MOVE | wm::SHOW_WINDOW | wm::WINDOW_POS_CHANGING | wm::WINDOW_POS_CHANGED | wm::STYLE_CHANGING | wm::STYLE_CHANGED | wm::UAH_DESTROY_WINDOW | wm::KEY_UP | wm::IME_SET_CONTEXT | wm::IME_NOTIFY | wm::SET_CURSOR | wm::MOUSE_ACTIVATE | wm::NC_HIT_TEST | wm::CONTEXT_MENU | wm::MOUSE_MOVE | wm::LEFT_UP | wm::RIGHT_UP | wm::MIDDLE_DOWN | wm::MIDDLE_UP | wm::CAPTURE_CHANGED | wm::UPDATE_UI_STATE | wm::QUERY_UI_STATE => {
            return Ok(Step::Ask(Call::Send { to: Forward::Default, hwnd, message: number, wparam, lparam }, Next::Returned));
        }
        // Alt と F10 の離しは親のメニューを開くので既定の手続きへ、他のキーは 0 (guest/treemouse.golden の cue.other)。
        wm::SYS_KEY_UP => {
            return match wparam {
                VK_MENU | VK_F10 => Ok(Step::Ask(Call::Send { to: Forward::Default, hwnd, message: number, wparam, lparam }, Next::Returned)),
                _ => done(0),
            };
        }
        wm::NC_DESTROY => {
            let Some(control) = state.trees.controls.remove(&hwnd) else {
                return done(0);
            };
            return Ok(Step::Ask(Call::Delete(control.made), Next::Answer(hwnd, 0)));
        }
        _ => {}
    }
    if super::paint::paints(number) {
        return super::paint::start(state, message, facts);
    }
    if number == wm::MOUSE_WHEEL {
        return super::scroll::wheeled(state, message, facts);
    }
    if number == wm::VSCROLL {
        return super::scroll::scrolled(state, message, facts);
    }
    if super::mouse::handles(number) {
        held(state.trees, hwnd)?.stale |= changes(number);
        return super::mouse::handle(state, message, facts);
    }
    let control = held(state.trees, hwnd)?;
    control.stale |= changes(number);
    match number {
        wm::DESTROY => {
            let flow = measured(control.tree.delete(None))?;
            notify::advance(state, Running { hwnd, flow, after: After::Value(0) }, facts, 0)
        }
        wm::SIZE => {
            let top = control.tree.top();
            control.tree.scroll_to(top, client(facts));
            finish(control, hwnd, facts, 0)
        }
        wm::SET_FOCUS | wm::KILL_FOCUS => notify::focus(state, message, facts),
        // 横にはみ出る名前は測っていない (後始末で止まる) ので、横の送りは何も変えない。
        wm::HSCROLL => done(0),
        wm::GET_TEXT | wm::GET_TEXT_LENGTH => Ok(Step::Ask(Call::Send { to: Forward::Default, hwnd, message: number, wparam, lparam }, Next::Returned)),
        wm::GET_DLG_CODE => done(DLG_CODE),
        wm::GET_FONT => done(control.font),
        // 0 は既定の書体を作り直して戻す。lParam の下の語が 0 でなければ描き直す (guest/treefont.golden)。
        wm::SET_FONT => {
            control.stale |= lparam & 0xFFFF != 0;
            if wparam == 0 {
                Ok(Step::Ask(Call::Font, Next::Remade(hwnd)))
            } else {
                control.font = wparam;
                Ok(Step::Ask(Call::Tall(wparam), Next::Sized(hwnd)))
            }
        }
        wm::KEY_DOWN | wm::SYS_KEY_DOWN => notify::key_down(control, message, facts),
        wm::CHAR => super::keys::typed(state, message, facts),
        TV_FIRST..=TV_LAST => items::message(state, message, facts),
        _ => refused(Comctl32Case::TreeMessage),
    }
}

/// 見た目を変えうるメッセージ (TVM_INSERTITEMA・DELETEITEM・EXPAND・SETINDENT・SELECTITEM・SETITEMA・SORTCHILDREN・
/// ENSUREVISIBLE・SETITEMHEIGHT・SETIMAGELIST と、キーと焦点と大きさ)。
const fn changes(message: u32) -> bool {
    matches!(message, 0x1100..=0x1102 | 0x1107 | 0x1109 | 0x110B | 0x110D | 0x1113 | 0x1114 | 0x111B | wm::KEY_DOWN | wm::SYS_KEY_DOWN | wm::CHAR | wm::SET_FOCUS | wm::KILL_FOCUS | wm::SIZE | 0x0201 | 0x0203 | 0x0204)
}

/// WM_CREATE: 様式と親を確かめて状態を作り、書体を作る。
fn create(state: View<'_>, message: Message, facts: Facts) -> Stepped {
    let style = facts.style & 0xFFFF;
    if style & !(TVS_HASBUTTONS | TVS_HASLINES | TVS_LINESATROOT | TVS_SHOWSELALWAYS | TVS_DISABLEDRAGDROP | TVS_NONEVENHEIGHT) != 0 {
        return refused(Comctl32Case::TreeStyle);
    }
    let Some(parent) = facts.parent else {
        return refused(Comctl32Case::TreeWindow);
    };
    let mut tree = Tree::default();
    tree.metrics.root_lines = style & TVS_LINESATROOT != 0;
    tree.metrics.buttons = style & TVS_HASBUTTONS != 0;
    tree.metrics.odd_heights = style & TVS_NONEVENHEIGHT != 0;
    state.trees.controls.insert(message.hwnd, Control { tree, font: 0, made: 0, parent, search: Vec::new(), typed: 0, ignored: 0, stale: false });
    Ok(Step::Ask(Call::Font, Next::Fonted(message.hwnd)))
}

/// 書体を作った: 親に知らせの形を問う。
pub(super) fn fonted(state: View<'_>, hwnd: sake_winapi::args::Hwnd, font: u32) -> Stepped {
    let control = held(state.trees, hwnd)?;
    control.font = font;
    control.made = font;
    Ok(Step::Ask(Call::Send { to: Forward::Send, hwnd: control.parent, message: wm::NOTIFY_FORMAT, wparam: hwnd.0, lparam: NF_QUERY }, Next::Formatted))
}

/// 作り直した既定の書体に替え、前の既定の書体を消す。
pub(super) fn remade(state: View<'_>, hwnd: sake_winapi::args::Hwnd, font: u32) -> Stepped {
    let control = held(state.trees, hwnd)?;
    let old = core::mem::replace(&mut control.made, font);
    control.font = font;
    Ok(Step::Ask(Call::Delete(old), Next::Replaced(hwnd)))
}

/// 今の書体の高さを引く。
pub(super) fn measure_font(state: View<'_>, hwnd: sake_winapi::args::Hwnd) -> Stepped {
    let font = held(state.trees, hwnd)?.font;
    Ok(Step::Ask(Call::Tall(font), Next::Sized(hwnd)))
}

/// 替えた書体の tmHeight `tall` で項目の高さを決め直す。
pub(super) fn sized(state: View<'_>, hwnd: sake_winapi::args::Hwnd, tall: i32) -> Stepped {
    held(state.trees, hwnd)?.tree.metrics.set_font(tall);
    Ok(Step::Ask(Call::Facts(hwnd), Next::Refit(hwnd, 0)))
}

/// 親の答えた知らせの形。
pub(super) fn formatted(format: u32) -> Stepped {
    if format == NFR_ANSI { done(0) } else { refused(Comctl32Case::TreeUnicodeParent) }
}

/// 項目の番号の語。0 は無い。
pub(super) fn item_of(word: u32) -> Option<ItemId> {
    (word != 0).then_some(ItemId(word))
}

/// 項目を足すときの cChildren。
pub(super) const fn declared(word: u32) -> Option<Declared> {
    match word {
        0 => Some(Declared::Counted),
        1 => Some(Declared::Yes),
        u32::MAX => Some(Declared::Asked),
        _ => None,
    }
}

/// クライアント。
pub(super) const fn area(facts: Facts) -> Client {
    client(facts)
}
