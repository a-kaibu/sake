//! ComboExProc のメッセージの振り分け。

use sake_winapi::args::{Hwnd, MessageNumber};
use sake_winapi::guest::Va;
use sake_winapi::portable::{MessageLparam, MessageWparam};
use sake_winapi::step::Operation;

use super::{After, Combos, Edited, Family, Function, Held, Items, Next, Procedure, Request, Sizing, Told, ask, default, done, held, edited, items, lacking, message, mismatched, refused, sizing};
use super::super::{Command, IMAGE, edit_change, item_height, style};
use crate::cases::Comctl32Case;

const WM_CREATE: u32 = 0x0001;
const WM_DESTROY: u32 = 0x0002;
const WM_SETFONT: u32 = 0x0030;
const WM_GETFONT: u32 = 0x0031;
const EM_SETMARGINS: u32 = 0x00D3;
/// EC_LEFTMARGIN | EC_RIGHTMARGIN。
const BOTH_MARGINS: u32 = 3;
const WM_MOVE: u32 = 0x0003;
const WM_SIZE: u32 = 0x0005;
const WM_SETTEXT: u32 = 0x000C;
const WM_GETTEXT: u32 = 0x000D;
const WM_GETTEXTLENGTH: u32 = 0x000E;
const WM_SHOWWINDOW: u32 = 0x0018;
const WM_CHILDACTIVATE: u32 = 0x0022;
const WM_WINDOWPOSCHANGING: u32 = 0x0046;
const WM_WINDOWPOSCHANGED: u32 = 0x0047;
const WM_NOTIFYFORMAT: u32 = 0x0055;
const WM_STYLECHANGING: u32 = 0x007C;
const WM_STYLECHANGED: u32 = 0x007D;
const WM_NCCREATE: u32 = 0x0081;
const WM_NCDESTROY: u32 = 0x0082;
const WM_NCPAINT: u32 = 0x0085;
const WM_ERASEBKGND: u32 = 0x0014;
const WM_PAINT: u32 = 0x000F;
const WM_CTLCOLOREDIT: u32 = 0x0133;
const WM_NCCALCSIZE: u32 = 0x0083;
const WM_UAHDESTROYWINDOW: u32 = 0x0090;
const WM_COMMAND: u32 = 0x0111;
const WM_PARENTNOTIFY: u32 = 0x0210;
/// NF_QUERY。
const NF_QUERY: u32 = 3;
const CB_GETCOUNT: u32 = 0x0146;
const CB_GETCURSEL: u32 = 0x0147;
const CB_RESETCONTENT: u32 = 0x014B;
const CB_SETCURSEL: u32 = 0x014E;
const CB_GETITEMHEIGHT: u32 = 0x0154;
const CBEM_SETIMAGELIST: u32 = 0x0402;
const CBEM_GETCOMBOCONTROL: u32 = 0x0406;
const CBEM_GETEDITCONTROL: u32 = 0x0407;
const CBEM_INSERTITEMW: u32 = 0x040B;
const CBEM_GETITEMW: u32 = 0x040D;
const CBEM_SETITEMW: u32 = 0x040C;
const CBEM_SETEXTENDEDSTYLE: u32 = 0x040E;
/// CCM_SETUNICODEFORMAT。
const CCM_SETUNICODEFORMAT: u32 = 0x2005;
/// CBES_EX_PATHWORDBREAKPROC。
const PATH_BREAKS: u32 = 4;

/// ComboBoxEx32 の手続き。
pub struct ComboExProc;

impl Operation for ComboExProc {
    type Args = (Hwnd, MessageNumber, MessageWparam, MessageLparam);
    type State<'a> = Combos<'a>;
    type Ask = Request;
    type Next = Next;

    fn start(mut state: Combos<'_>, (hwnd, number, wparam, lparam): Self::Args) -> Procedure {
        // 32 ビットの呼び出しの引数は下の語が値。
        let (number, value, pointer) = (number.0, sake_num::low_word(wparam.0), sake_num::low_word(lparam.0));
        match number {
            WM_NCCREATE => born(&mut state, hwnd, value, pointer),
            WM_CREATE => ask(Request::Family(hwnd), Next::Creating(hwnd)),
            WM_NCDESTROY => {
                state.combos.remove(&hwnd.0);
                done(0)
            }
            WM_WINDOWPOSCHANGED => {
                held(state.combos, hwnd)?;
                ask(Request::Window(hwnd), Next::Measuring(hwnd, Sizing::Moved(number, value, pointer)))
            }
            WM_MOVE | WM_SIZE | WM_CHILDACTIVATE | WM_SHOWWINDOW | WM_WINDOWPOSCHANGING | WM_NOTIFYFORMAT | WM_STYLECHANGING | WM_STYLECHANGED | WM_NCCALCSIZE | WM_UAHDESTROYWINDOW | WM_PARENTNOTIFY | WM_NCPAINT | WM_ERASEBKGND | WM_PAINT | WM_CTLCOLOREDIT => {
                default(hwnd, number, value, pointer)
            }
            WM_DESTROY => {
                let font = held(state.combos, hwnd)?.font;
                ask(Request::DeleteFont(font), Next::Unfonted(hwnd, value, pointer))
            }
            WM_GETFONT => done(held(state.combos, hwnd)?.font),
            WM_SETTEXT | WM_GETTEXT | WM_GETTEXTLENGTH => {
                let edit = held(state.combos, hwnd)?.edit;
                ask(Request::Call(Function::Send, vec![edit, number, value, pointer]), Next::Defaulted)
            }
            WM_COMMAND if pointer == held(state.combos, hwnd)?.combo => ask(Request::Family(hwnd), Next::Commanding(hwnd, value)),
            CCM_SETUNICODEFORMAT if value == 1 => {
                held(state.combos, hwnd)?;
                done(1)
            }
            CBEM_SETIMAGELIST if value == 0 => ask(Request::ImageSize(pointer), Next::Imaged(hwnd, pointer)),
            CBEM_SETEXTENDEDSTYLE if value == PATH_BREAKS && pointer == PATH_BREAKS => done(core::mem::replace(&mut held(state.combos, hwnd)?.extended, pointer)),
            CBEM_GETCOMBOCONTROL => done(held(state.combos, hwnd)?.combo),
            CBEM_GETEDITCONTROL => done(held(state.combos, hwnd)?.edit),
            CBEM_INSERTITEMW if value == 0 => items::insert(&mut state, hwnd, pointer),
            CBEM_GETITEMW if value == 0 => items::get(&mut state, hwnd, pointer),
            CBEM_SETITEMW if value == 0 => edited::set(&mut state, hwnd, pointer),
            CB_GETCOUNT => {
                let count = held(state.combos, hwnd)?.items.items.len();
                done(u32::try_from(count).map_err(|_| message())?)
            }
            CB_GETCURSEL => done(held(state.combos, hwnd)?.items.current()),
            CB_SETCURSEL => items::choose(state.combos, hwnd, value),
            CB_GETITEMHEIGHT if value == u32::MAX => {
                let look = held(state.combos, hwnd)?.look();
                done(item_height(look).cast_unsigned())
            }
            CB_RESETCONTENT => {
                let left = held(state.combos, hwnd)?.items.clear();
                items::deleting(hwnd, left)
            }
            _ => Err(message()),
        }
    }

    fn resume(mut state: Combos<'_>, next: Next, reply: Told) -> Procedure {
        match (next, reply) {
            (Next::Defaulted, Told::Value(value)) => done(value),
            (Next::Born(hwnd, value, structure), Told::Yes(true)) => default(hwnd, WM_NCCREATE, value, structure),
            (Next::Born(..), Told::Yes(false)) => Err(lacking()),
            (Next::Creating(hwnd), Told::Family(family)) => {
                let parent = family.ok_or_else(lacking)?.parent;
                ask(Request::Version6, Next::Versioned(hwnd, parent))
            }
            (Next::Versioned(hwnd, parent), Told::Yes(version6)) => ask(Request::Inner(hwnd), Next::Inned(hwnd, parent, version6)),
            (Next::Inned(hwnd, parent, version6), Told::Inner { combo, edit }) => {
                let held = Held { items: Items::default(), edited: Edited::default(), version6, combo, edit, font: 0, images: 0, extended: 0 };
                state.combos.insert(hwnd.0, held);
                ask(Request::Font, Next::Fonted(hwnd, parent))
            }
            (Next::Fonted(hwnd, parent), Told::Value(font)) => {
                let held = held(state.combos, hwnd)?;
                held.font = font;
                ask(Request::Call(Function::Send, vec![held.combo, WM_SETFONT, font, 0]), Next::ComboFonted(hwnd, parent))
            }
            // Edit の無いコンボボックス (CBS_DROPDOWNLIST) は、親への問いに進む。
            (Next::ComboFonted(hwnd, parent), Told::Value(_)) => {
                let held = held(state.combos, hwnd)?;
                if held.edit == 0 {
                    ask(Request::Call(Function::Send, vec![parent.0, WM_NOTIFYFORMAT, hwnd.0, NF_QUERY]), Next::Notified(hwnd))
                } else {
                    ask(Request::Call(Function::Send, vec![held.edit, WM_SETFONT, held.font, 0]), Next::EditFonted(hwnd, parent))
                }
            }
            // 中の Edit の左右の余白は 0 (Windows 実機 guest/comboex.golden の margins)。
            (Next::EditFonted(hwnd, parent), Told::Value(_)) => {
                let edit = held(state.combos, hwnd)?.edit;
                ask(Request::Call(Function::Send, vec![edit, EM_SETMARGINS, BOTH_MARGINS, 0]), Next::EditSpaced(hwnd, parent))
            }
            (Next::EditSpaced(hwnd, parent), Told::Value(_)) => ask(Request::Call(Function::Send, vec![parent.0, WM_NOTIFYFORMAT, hwnd.0, NF_QUERY]), Next::Notified(hwnd)),
            (Next::Unfonted(hwnd, value, pointer), Told::Done) => default(hwnd, WM_DESTROY, value, pointer),
            (Next::Notified(hwnd), Told::Value(_)) => ask(Request::Window(hwnd), Next::Measuring(hwnd, Sizing::Created)),
            (Next::Measuring(hwnd, why), Told::Window(window)) => sizing::measured(state.combos, hwnd, why, window),
            (Next::Sized(hwnd, why), Told::Value(_)) => sizing::sized(hwnd, why),
            (Next::Widening(hwnd, finish), Told::Width(width)) => sizing::widened(state.combos, hwnd, finish, width),
            (Next::Seated(finish), Told::Done) => sizing::seated(finish),
            (Next::Imaged(hwnd, list), Told::ImageSize(size)) => imaged(state, hwnd, list, size),
            (Next::Commanding(hwnd, wparam), Told::Family(family)) => commanded(hwnd, wparam, family),
            (Next::Addressing(_, words, after), Told::Family(family)) => items::addressed(words, after, family),
            (Next::Blocked(parent, id, after), Told::Value(block)) => items::send(parent, id, after, block),
            (Next::Chosen(edit, index), Told::Value(block)) => items::chosen(edit, index, block),
            (Next::Sent(block, After::Filled { at, mask }), Told::Value(_)) => {
                edited::filled(&mut state, block, at, mask)?;
                ask(Request::Return(block), Next::Returned(After::Answer(1)))
            }
            (Next::Sent(block, after), Told::Value(_)) => ask(Request::Return(block), Next::Returned(after)),
            (Next::Read(hwnd, at), Told::Value(_)) => edited::fields(&mut state, hwnd, at),
            (Next::Returned(after), Told::Done) => items::after(after),
            _ => Err(mismatched()),
        }
    }
}

/// WM_NCCREATE: WS_BORDER を外して DefWindowProcW に渡す。
///
/// # 契約
/// - 拒む: 記録していない様式
/// - 失敗: 読めない番地
/// - 後: 様式を直す問い @test(sake::guests comboex::the_default_host_matches_windows)
fn born(state: &mut Combos<'_>, hwnd: Hwnd, value: u32, structure: u32) -> Procedure {
    let [_, _, _, _, _, _, _, _, created, _, _, _] = state.guest.words::<12>(Va::new(structure))?;
    style(created).ok_or_else(|| refused(Comctl32Case::ComboExStyle))?;
    ask(Request::Unframe(hwnd), Next::Born(hwnd, value, structure))
}

/// CBEM_SETIMAGELIST: 画像の並びを替えて、高さを直して中を置き直し、前の並びを返す。
///
/// # 契約
/// - 拒む: 16 画素でない並び、状態の無いウィンドウ
/// - 後: 前の並び @test(sake::guests comboex::the_default_host_matches_windows)
fn imaged(state: Combos<'_>, hwnd: Hwnd, list: u32, size: Option<(i32, i32)>) -> Procedure {
    let side = i32::try_from(IMAGE).map_err(|_| message())?;
    if size != Some((side, side)) {
        return Err(message());
    }
    let old = core::mem::replace(&mut held(state.combos, hwnd)?.images, list);
    // 版 6 は画像の並びで項目が高くなる。高さを直した後の WM_WINDOWPOSCHANGED が中を置く。
    ask(Request::Window(hwnd), Next::Measuring(hwnd, Sizing::Images(old)))
}

/// WM_COMMAND: Edit の文字が変わった知らせを親に送る。
///
/// # 契約
/// - 拒む: 子でないウィンドウ、測っていない知らせ
/// - 後: 親へ WM_COMMAND @test(sake::guests comboex::the_default_host_matches_windows)
fn commanded(hwnd: Hwnd, wparam: u32, family: Option<Family>) -> Procedure {
    let Family { parent, id } = family.ok_or_else(lacking)?;
    let told = edit_change(Command { wparam, id }).ok_or_else(message)?;
    ask(Request::Call(Function::Send, vec![parent.0, WM_COMMAND, told, hwnd.0]), Next::Defaulted)
}
