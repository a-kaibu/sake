//! フォルダーの中身を木の子として入れる。

use sake_save::Save;
use sake_winapi::guest::Va;
use sake_winapi::step::Step;

use super::{BrowseCase, Boxes, Export, Next, Node, Request, Returns, Told, Turn, allocate, call, choosing, done, mismatched, open_at, open_mut, opening, refused, value};
use crate::browse::{Entry, children};

const TVM_INSERTITEM: u32 = 0x1100;
/// TVI_ROOT。
const ROOT: u32 = 0xFFFF_0000;
/// TVI_LAST。
const LAST: u32 = 0xFFFF_0002;
/// TVIF_TEXT・IMAGE・PARAM・SELECTEDIMAGE・CHILDREN。
const MASK: u32 = 0x67;
/// フォルダーの画像の番号。
pub const FOLDER_IMAGE: u32 = 3;
/// TVINSERTSTRUCTA の大きさ。
const RECORD: u32 = 48;
/// その中の pszText の位置。
const TEXT_AT: u32 = 24;

/// 入れ終わった後の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum After {
    /// 根の子を入れた: 根を開く。
    Root,
    /// 開く知らせの答え。
    Expanding,
    /// 選ぶ道筋を辿る。
    Walk(choosing::Walk),
}

/// 入れる子の一つ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Pending {
    name: Vec<u16>,
    text: Vec<u16>,
    expandable: bool,
}

/// 子を入れる段。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Stage {
    /// 根の項目のブロックを取った。
    RootBlocked { hwnd: u32, rest: Vec<Pending> },
    /// 根を入れた。
    RootInserted { hwnd: u32, block: u32, rest: Vec<Pending> },
    /// 開くフォルダーの中身を引いた。
    Listed { hwnd: u32, node: usize, after: After },
    /// 子の項目のブロックを取った。
    Blocked { hwnd: u32, node: usize, index: usize, rest: Vec<Pending>, after: After },
    /// 最後のブロックを返した。
    Freed { hwnd: u32, after: After },
    /// 子を入れた。
    Inserted { hwnd: u32, node: usize, index: usize, block: u32, rest: Vec<Pending>, after: After },
}

/// フォルダーの中身の、入れる子の列。
fn pending(entries: &[Entry]) -> Result<Vec<Pending>, sake_winapi::step::Halt> {
    let listed = children(entries, false, super::path::upper).map_err(|_| refused(BrowseCase::Folder))?;
    Ok(listed.into_iter().map(|child| Pending { name: child.name, text: child.text, expandable: child.expandable }).collect())
}

/// 名前 `text` の項目の TVINSERTSTRUCTA の後に名前を続けたバイト (pszText は後で入れる)。
fn record(parent: u32, text: &[u16], expandable: bool, node: usize) -> Result<Vec<u8>, sake_winapi::step::Halt> {
    let mut name = Vec::with_capacity(text.len());
    for &unit in text {
        name.push(u8::try_from(unit).ok().filter(u8::is_ascii).ok_or_else(|| refused(BrowseCase::Name))?);
    }
    let param = u32::try_from(node).map_err(|_| refused(BrowseCase::Folder))?;
    let fields = [parent, LAST, MASK, 0, 0, 0, 0, 0, FOLDER_IMAGE, FOLDER_IMAGE, u32::from(expandable), param];
    let mut bytes: Vec<u8> = fields.iter().flat_map(|word| word.to_le_bytes()).collect();
    bytes.extend_from_slice(&name);
    bytes.push(0);
    Ok(bytes)
}

/// ブロック `block` の pszText を後ろの名前にする。
fn point_text(state: &mut Boxes<'_>, block: u32) -> Result<(), sake_winapi::step::Halt> {
    state.guest.write(Va::new(block.wrapping_add(TEXT_AT)), &block.wrapping_add(RECORD).to_le_bytes())
}

fn send(state: &Boxes<'_>, hwnd: u32, block: u32, next: Stage) -> Turn {
    let tree = open_at(state.open, hwnd)?.tree;
    call(Export::Send, vec![tree, TVM_INSERTITEM, 0, block], next)
}

/// 根のフォルダーの中身 `entries` で、根の項目を入れる。
pub(super) fn root(state: &Boxes<'_>, hwnd: u32, entries: &[Entry]) -> Turn {
    let rest = pending(entries)?;
    let parts = &open_at(state.open, hwnd)?.nodes.first().ok_or_else(mismatched)?.parts;
    let name = parts.last().ok_or_else(|| refused(BrowseCase::DriveRoot))?;
    let bytes = record(ROOT, name, !rest.is_empty(), 0)?;
    allocate(Vec::new(), bytes, Stage::RootBlocked { hwnd, rest })
}

/// 項目 `node` の子を引いて入れ、`after` を続ける。
pub(super) fn open_folder(state: &Boxes<'_>, hwnd: u32, node: usize, after: After) -> Turn {
    let parts = open_at(state.open, hwnd)?.nodes.get(node).ok_or_else(mismatched)?.parts.clone();
    Ok(Step::Ask(Request::List(parts), Next::from(Stage::Listed { hwnd, node, after })))
}

/// `rest` の次の子を入れる。無くなれば `after`。`free` は返すブロック。
fn next(state: &mut Boxes<'_>, hwnd: u32, node: usize, mut rest: Vec<Pending>, after: After, free: Returns) -> Turn {
    if rest.is_empty() {
        let open = open_mut(state.open, hwnd)?;
        open.nodes.get_mut(node).ok_or_else(mismatched)?.filled = true;
        return if free.is_empty() { finish(state, hwnd, after) } else { Ok(Step::Ask(Request::Free(free), Next::from(Stage::Freed { hwnd, after }))) };
    }
    let child = rest.remove(0);
    let open = open_mut(state.open, hwnd)?;
    let parent = open.nodes.get(node).ok_or_else(mismatched)?;
    let mut parts = parent.parts.clone();
    parts.push(child.name);
    let handle = parent.handle;
    let index = open.nodes.len();
    open.nodes.push(Node { parts, handle: 0, filled: false });
    let bytes = record(handle, &child.text, child.expandable, index)?;
    allocate(free, bytes, Stage::Blocked { hwnd, node, index, rest, after })
}

fn finish(state: &Boxes<'_>, hwnd: u32, after: After) -> Turn {
    match after {
        After::Root => opening::expand_root(state, hwnd),
        After::Expanding => done(0),
        After::Walk(walk) => choosing::walk(state, hwnd, walk),
    }
}

/// 呼んだ関数が戻った後の `stage` を続ける。
pub(super) fn resumed(state: &mut Boxes<'_>, stage: Stage, reply: &Told) -> Turn {
    match stage {
        Stage::RootBlocked { hwnd, rest } => {
            let block = value(reply)?;
            point_text(state, block)?;
            send(state, hwnd, block, Stage::RootInserted { hwnd, block, rest })
        }
        Stage::RootInserted { hwnd, block, rest } => {
            let handle = value(reply)?;
            open_mut(state.open, hwnd)?.nodes.first_mut().ok_or_else(mismatched)?.handle = handle;
            next(state, hwnd, 0, rest, After::Root, vec![(block, "木の項目の欄")])
        }
        Stage::Freed { hwnd, after } => finish(state, hwnd, after),
        Stage::Listed { hwnd, node, after } => {
            let Told::Entries(entries) = reply else { return Err(mismatched()) };
            next(state, hwnd, node, pending(entries)?, after, Vec::new())
        }
        Stage::Blocked { hwnd, node, index, rest, after } => {
            let block = value(reply)?;
            point_text(state, block)?;
            send(state, hwnd, block, Stage::Inserted { hwnd, node, index, block, rest, after })
        }
        Stage::Inserted { hwnd, node, index, block, rest, after } => {
            let handle = value(reply)?;
            open_mut(state.open, hwnd)?.nodes.get_mut(index).ok_or_else(mismatched)?.handle = handle;
            next(state, hwnd, node, rest, after, vec![(block, "木の項目の欄")])
        }
    }
}
