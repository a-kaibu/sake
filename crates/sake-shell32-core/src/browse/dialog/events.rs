//! BrowseDlgProc のメッセージの振り分け。

use sake_num::low_word;
use sake_save::Save;
use sake_winapi::encoding::Encoding;
use sake_winapi::args::{Hwnd, MessageNumber};
use sake_winapi::portable::{MessageWparam, ProcedureLparam};
use sake_winapi::step::{Operation, Step};

use super::filling::After;
use super::{BrowseCase, Boxes, Export, Next, Request, Told, Turn, call, choosing, done, filling, open_at, open_mut, opening, path, refused, shape, value};
use crate::browse::request;
use crate::browse::request::Request as Order;
use crate::browse::template::{STATUS_ID, TREE_ID};

const WM_DESTROY: u32 = 0x0002;
const WM_CLOSE: u32 = 0x0010;
const WM_NOTIFY: u32 = 0x004E;
const WM_NOTIFYFORMAT: u32 = 0x0055;
const WM_INITDIALOG: u32 = 0x0110;
const WM_COMMAND: u32 = 0x0111;
/// NFR_ANSI。
const ANSI: u32 = 1;
/// TVN_ITEMEXPANDINGA。
const EXPANDING: u32 = 0xFFFF_FE6B;
/// TVN_SELCHANGEDA。
const SELCHANGED: u32 = 0xFFFF_FE6E;
const TVE_EXPAND: u32 = 2;
/// 識別子。
const OK: u32 = 1;
const CANCEL: u32 = 2;

/// 頼みの段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Stage {
    /// WM_NOTIFYFORMAT の答えを置いた。
    Formatted,
    /// 欄を引いて、その文字を置く。
    Status { lparam: u32, encoding: Encoding },
    /// OK を引いて、使えるかを変える。
    Enabling { on: u32 },
    /// OK を引いて、文字を変える。
    Labelling { lparam: u32 },
    /// ANSI に直した文字のブロックを取った。
    Converted { to: u32 },
    /// 直した文字を置いた。
    Shown { block: u32 },
    /// 欄を変えた。
    Changed,
}

/// BrowseDlgProc。
pub struct BrowseProc;

impl Operation for BrowseProc {
    type Args = (Hwnd, MessageNumber, MessageWparam, ProcedureLparam);
    type State<'a> = Boxes<'a>;
    type Ask = Request;
    type Next = Next;

    fn start(mut state: Boxes<'_>, (hwnd, message, wparam, lparam): Self::Args) -> Turn {
        let (hwnd, message) = (hwnd.0, message.0);
        // 使う値は下の 32 ビット (番号と、4 GiB より下の番地)。
        let (wparam, lparam) = (low_word(wparam.0), low_word(lparam.value));
        let state = &mut state;
        match message {
            WM_NOTIFYFORMAT => call(Export::SetLong, vec![hwnd, 0, ANSI], Stage::Formatted),
            WM_INITDIALOG => opening::start(state, hwnd, lparam),
            WM_NOTIFY => notified(state, hwnd, lparam),
            WM_COMMAND if wparam & 0xFFFF == OK => choosing::accept(state, hwnd),
            WM_COMMAND if wparam & 0xFFFF == CANCEL => choosing::cancel(state, hwnd),
            WM_CLOSE => choosing::cancel(state, hwnd),
            WM_DESTROY => {
                state.open.remove(&hwnd);
                done(0)
            }
            other => ordered(state, hwnd, (other, wparam, lparam)),
        }
    }

    fn resume(mut state: Boxes<'_>, next: Next, reply: Told) -> Turn {
        super::resumed(&mut state, next, reply)
    }
}

/// 木の知らせ。
fn notified(state: &mut Boxes<'_>, hwnd: u32, at: u32) -> Turn {
    let Some(open) = state.open.get(&hwnd) else { return done(0) };
    let tree = open.tree;
    let shape::Notice { from, id, code } = shape::header(&mut state.guest, at, state.word)?;
    if from != tree || id != u32::from(TREE_ID) || !matches!(code, EXPANDING | SELCHANGED) {
        return done(0);
    }
    let (action, node) = shape::tree_notice(&mut state.guest, at, state.word)?;
    let node = usize::try_from(node).map_err(|_| refused(BrowseCase::Folder))?;
    if code == EXPANDING {
        let filled = open_at(state.open, hwnd)?.nodes.get(node).map(|node| node.filled);
        return match filled {
            Some(false) if action == TVE_EXPAND => filling::open_folder(state, hwnd, node, After::Expanding),
            _ => done(0),
        };
    }
    let open = open_mut(state.open, hwnd)?;
    open.selected = node;
    if open.quiet {
        return done(0);
    }
    open.changed = true;
    choosing::announce(state, hwnd, choosing::Then::Answer)
}

/// 呼び返しの BFFM_* の指図。
fn ordered(state: &mut Boxes<'_>, hwnd: u32, (message, wparam, lparam): (u32, u32, u32)) -> Turn {
    let Some(order) = request(message) else { return done(0) };
    if !state.open.contains_key(&hwnd) {
        return done(0);
    }
    match order {
        Order::StatusText { encoding } => call(Export::Item, vec![hwnd, u32::from(STATUS_ID)], Stage::Status { lparam, encoding }),
        Order::EnableOk => call(Export::Item, vec![hwnd, OK], Stage::Enabling { on: u32::from(lparam != 0) }),
        Order::OkText => call(Export::Item, vec![hwnd, OK], Stage::Labelling { lparam }),
        Order::Expand => done(0),
        Order::Select { encoding } => {
            let target = if wparam == 0 {
                path::parts_in(&mut state.guest, lparam)?
            } else {
                let units = path::text_at(&mut state.guest, lparam, encoding)?;
                let bytes: Option<Vec<u8>> = units.iter().map(|&unit| u8::try_from(unit).ok()).collect();
                let Some(target) = bytes.and_then(|bytes| path::parts_of(&bytes)) else { return done(0) };
                target
            };
            choosing::select(state, hwnd, target)
        }
    }
}

/// `to` の文字を `text` の文字列にする。木の窓は ANSI なので、W の文字列は ANSI に直して置く。
fn write(state: &mut Boxes<'_>, to: u32, text: u32, encoding: Encoding) -> Turn {
    match encoding {
        Encoding::Wide => {
            let units = path::text_at(&mut state.guest, text, encoding)?;
            Ok(Step::Ask(Request::Ansi(units), Next::from(Stage::Converted { to })))
        }
        Encoding::Ansi => call(Export::SetText, vec![to, text], Stage::Changed),
    }
}

/// 呼んだ関数が戻った後の `stage` を続ける。
pub(super) fn resumed(state: &mut Boxes<'_>, stage: Stage, reply: &Told) -> Turn {
    match stage {
        Stage::Formatted => done(ANSI),
        Stage::Status { lparam, encoding } => write(state, value(reply)?, lparam, encoding),
        Stage::Enabling { on } => call(Export::Enable, vec![value(reply)?, on], Stage::Changed),
        Stage::Labelling { lparam } => write(state, value(reply)?, lparam, Encoding::Wide),
        Stage::Converted { to } => {
            let block = value(reply)?;
            call(Export::SetText, vec![to, block], Stage::Shown { block })
        }
        Stage::Shown { block } => Ok(Step::Ask(Request::Free(vec![(block, "直した文字")]), Next::from(Stage::Changed))),
        Stage::Changed => done(0),
    }
}

