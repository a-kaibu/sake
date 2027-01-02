//! 選びの知らせ、道筋を辿って選ぶこと、OK と Cancel の答え。

use sake_save::Save;
use sake_winapi::encoding::Encoding;
use sake_winapi::guest::Va;
use sake_winapi::step::Step;

use super::filling::{After, FOLDER_IMAGE};
use super::{BrowseCase, Boxes, Export, Next, Request, Told, Turn, allocate, call, done, filling, info_at, mismatched, open_at, open_mut, opening, path, refused, shape, value};

const TVM_SELECTITEM: u32 = 0x110B;
const TVM_EXPAND: u32 = 0x1102;
const TVE_EXPAND: u32 = 2;
const TVGN_CARET: u32 = 9;
/// 呼び返しの BFFM_SELCHANGED。
const SELCHANGED: u32 = 2;

/// 知らせた後の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Then {
    /// WM_INITDIALOG の終わりに焦点を移す。
    Focus,
    /// 知らせに 0 を答える。
    Answer,
}

/// 道筋を辿って選ぶ先。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Walk {
    /// 選ぶ道筋の、C: からの名前。
    pub target: Vec<Vec<u16>>,
    /// 辿っている項目の番号。
    pub node: usize,
}

/// 段。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Stage {
    /// 選びの ITEMIDLIST のブロックを取った。
    Told { hwnd: u32, then: Then },
    /// BFFM_SELCHANGED が戻った。
    Announced { hwnd: u32, list: u32, then: Then },
    /// 知らせた ITEMIDLIST を返した。
    Returned { hwnd: u32, then: Then },
    /// 焦点を移した。
    Focused,
    /// 辿る途中の項目を開いた。
    Opened { hwnd: u32, walk: Walk },
    /// 目当てを選んだ。
    Chosen,
    /// 答えの ITEMIDLIST のブロックを取った。
    Answering { hwnd: u32 },
    /// EndDialog が戻った。
    Closed { result: u32 },
}

/// 選んでいる項目の名前の列。
fn selection(state: &Boxes<'_>, hwnd: u32) -> Result<Vec<Vec<u16>>, sake_winapi::step::Halt> {
    let open = open_at(state.open, hwnd)?;
    Ok(open.nodes.get(open.selected).ok_or_else(mismatched)?.parts.clone())
}

/// 呼び返しに、選んでいる項目を知らせる。呼び返しが無ければ `then` だけ。
pub(super) fn announce(state: &mut Boxes<'_>, hwnd: u32, then: Then) -> Turn {
    let (info, _) = info_at(&mut state.guest, open_at(state.open, hwnd)?.info, state.word)?;
    if info.callback == 0 {
        return after(state, hwnd, then);
    }
    let list = path::id_list(&selection(state, hwnd)?)?;
    allocate(Vec::new(), list, Stage::Told { hwnd, then })
}

fn after(state: &Boxes<'_>, hwnd: u32, then: Then) -> Turn {
    match then {
        Then::Focus => opening::focus(state, hwnd),
        Then::Answer => done(0),
    }
}

/// 道筋を一段辿る。目当ての項目に着けば選び、無ければ何もしない。
pub(super) fn walk(state: &Boxes<'_>, hwnd: u32, walking: Walk) -> Turn {
    let open = open_at(state.open, hwnd)?;
    let node = open.nodes.get(walking.node).ok_or_else(mismatched)?;
    let depth = node.parts.len();
    if depth == walking.target.len() {
        let args = vec![open.tree, TVM_SELECTITEM, TVGN_CARET, node.handle];
        return call(Export::Send, args, Stage::Chosen);
    }
    if !node.filled {
        return filling::open_folder(state, hwnd, walking.node, After::Walk(walking));
    }
    let args = vec![open.tree, TVM_EXPAND, TVE_EXPAND, node.handle];
    call(Export::Send, args, Stage::Opened { hwnd, walk: walking })
}

/// `target` の道筋を根から辿って選ぶ。根の外の道筋は何もしない。
pub(super) fn select(state: &Boxes<'_>, hwnd: u32, target: Vec<Vec<u16>>) -> Turn {
    let root = &open_at(state.open, hwnd)?.nodes.first().ok_or_else(mismatched)?.parts;
    let inside = target.len() >= root.len() && root.iter().zip(&target).all(|(one, other)| path::same_name(one, other));
    if inside { walk(state, hwnd, Walk { target, node: 0 }) } else { done(0) }
}

/// 開いた項目の子のうち、道筋の次の名前の項目を辿る。
fn descend(state: &Boxes<'_>, hwnd: u32, walking: Walk) -> Turn {
    let open = open_at(state.open, hwnd)?;
    let parts = &open.nodes.get(walking.node).ok_or_else(mismatched)?.parts;
    let Some(name) = walking.target.get(parts.len()) else { return Err(mismatched()) };
    let child = open.nodes.iter().position(|node| {
        node.parts.len() == parts.len().saturating_add(1)
            && node.parts.iter().zip(parts).all(|(one, other)| one == other)
            && node.parts.last().is_some_and(|last| path::same_name(last, name))
    });
    match child {
        Some(node) => walk(state, hwnd, Walk { node, ..walking }),
        None => done(0),
    }
}

/// OK: 選んでいる項目の ITEMIDLIST を作る。
pub(super) fn accept(state: &Boxes<'_>, hwnd: u32) -> Turn {
    let list = path::id_list(&selection(state, hwnd)?)?;
    allocate(Vec::new(), list, Stage::Answering { hwnd })
}

/// 表示名の欄に `name` を書く。
fn display(state: &mut Boxes<'_>, hwnd: u32, name: &[u16]) -> Result<(), sake_winapi::step::Halt> {
    let open = open_at(state.open, hwnd)?;
    let (address, encoding) = (open.info, open.encoding);
    let (info, _) = info_at(&mut state.guest, address, state.word)?;
    if info.display == 0 {
        return Ok(());
    }
    let mut bytes = Vec::new();
    for &unit in name.iter().chain(&[0]) {
        match encoding {
            Encoding::Wide => bytes.extend_from_slice(&unit.to_le_bytes()),
            Encoding::Ansi => bytes.push(u8::try_from(unit).ok().filter(u8::is_ascii).ok_or_else(|| refused(BrowseCase::Name))?),
        }
    }
    state.guest.write(Va::new(info.display), &bytes)
}

/// Cancel: 表示名を空にして閉じる。
pub(super) fn cancel(state: &mut Boxes<'_>, hwnd: u32) -> Turn {
    display(state, hwnd, &[])?;
    call(Export::EndDialog, vec![hwnd, 0], Stage::Closed { result: 1 })
}

/// 呼んだ関数が戻った後の `stage` を続ける。
pub(super) fn resumed(state: &mut Boxes<'_>, stage: Stage, reply: &Told) -> Turn {
    match stage {
        Stage::Told { hwnd, then } => {
            let list = value(reply)?;
            let (info, _) = info_at(&mut state.guest, open_at(state.open, hwnd)?.info, state.word)?;
            let args = [u64::from(hwnd), u64::from(SELCHANGED), u64::from(list), info.param];
            let request = Request::Callback { target: info.callback, args };
            Ok(Step::Ask(request, Next::from(Stage::Announced { hwnd, list, then })))
        }
        Stage::Announced { hwnd, list, then } => {
            let free = vec![(list, "呼び返しに渡した ITEMIDLIST")];
            Ok(Step::Ask(Request::Free(free), Next::from(Stage::Returned { hwnd, then })))
        }
        Stage::Returned { hwnd, then } => after(state, hwnd, then),
        Stage::Focused | Stage::Chosen => done(0),
        Stage::Opened { hwnd, walk } => descend(state, hwnd, walk),
        Stage::Answering { hwnd } => {
            let list = value(reply)?;
            let name = selection(state, hwnd)?.last().cloned().ok_or_else(|| refused(BrowseCase::DriveRoot))?;
            display(state, hwnd, &name)?;
            let address = open_at(state.open, hwnd)?.info;
            state.guest.write(Va::new(address.wrapping_add(shape::image_at(state.word))), &FOLDER_IMAGE.to_le_bytes())?;
            open_mut(state.open, hwnd)?.quiet = true;
            call(Export::EndDialog, vec![hwnd, list], Stage::Closed { result: 1 })
        }
        Stage::Closed { result } => done(result),
    }
}
