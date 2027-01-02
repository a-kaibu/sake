//! 項目を足す・問う・選ぶ・開く TVM_*。


use super::super::flow::{Action, Flow, Fold};
use super::super::images::{Images, SizeWord};
use super::super::metrics::hit;
use super::super::order::Side;
use super::super::wire::{self, Item, ItemLayout};
use super::super::{ItemId, Tree};
use super::{After, Call, Facts, Message, Next, Running, count, Stepped, View, done, held, measured, messages, notify, refused, va};
use crate::cases::Comctl32Case;
use sake_geom::Point;
use sake_winapi::guest::Guest;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::step::{Halt, Step};
use sake_winapi::word::Word;

pub(super) mod insert;
mod write;
pub(super) mod read;

use insert::read_insert;
use read::get;

pub use insert::Pending;
pub use read::Wanted;

/// 読み取りの失敗を止まる訳にする。
pub(super) fn words<const N: usize>(guest: &mut Guest<'_>, at: u32) -> Result<[u32; N], Halt> {
    guest.words::<N>(va(at))
}

/// 語をリトルエンディアンで書く。
pub(super) fn put(guest: &mut Guest<'_>, at: u32, words: &[u32]) -> Result<(), Halt> {
    let mut bytes = Vec::new();
    for word in words {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    guest.write(va(at), &bytes)
}

/// `at` の TVITEMA を読み、元のバイトと共に返す。
pub(super) fn item_at(guest: &mut Guest<'_>, at: u32, word: Word) -> Result<(Item, Vec<u8>), Halt> {
    let raw = match word {
        Word::Narrow => guest.read::<40>(va(at))?.to_vec(),
        Word::Wide => guest.read::<56>(va(at))?.to_vec(),
    };
    Ok((ItemLayout::of(word).read(&raw), raw))
}

/// TVM_*。
mod tvm {
    pub const INSERT: u32 = 0x1100;
    pub const DELETE: u32 = 0x1101;
    pub const EXPAND: u32 = 0x1102;
    pub const GET_RECT: u32 = 0x1104;
    pub const GET_COUNT: u32 = 0x1105;
    pub const GET_INDENT: u32 = 0x1106;
    pub const SET_INDENT: u32 = 0x1107;
    pub const GET_NEXT: u32 = 0x110A;
    pub const SELECT: u32 = 0x110B;
    pub const GET_ITEM: u32 = 0x110C;
    pub const VISIBLE_COUNT: u32 = 0x1110;
    pub const HIT_TEST: u32 = 0x1111;
    pub const SORT: u32 = 0x1113;
    pub const ENSURE: u32 = 0x1114;
    pub const GET_SEARCH: u32 = 0x1117;
    pub const SET_HEIGHT: u32 = 0x111B;
    pub const GET_IMAGE_LIST: u32 = 0x1108;
    pub const SET_IMAGE_LIST: u32 = 0x1109;
    pub const SET_ITEM: u32 = 0x110D;
    pub const GET_HEIGHT: u32 = 0x111C;
    pub const GET_STATE: u32 = 0x1127;
}

/// TVI_ROOT・TVI_FIRST・TVI_LAST・TVI_SORT。
const ROOT: u32 = 0xFFFF_0000;
const FIRST: u32 = 0xFFFF_0001;
const LAST: u32 = 0xFFFF_0002;
const SORTED: u32 = 0xFFFF_0003;
/// TVGN_*。
const NEXT_ROOT: u32 = 0;
const NEXT: u32 = 1;
const PREVIOUS: u32 = 2;
const PARENT: u32 = 3;
const CHILD: u32 = 4;
const FIRST_VISIBLE: u32 = 5;
const NEXT_VISIBLE: u32 = 6;
const PREVIOUS_VISIBLE: u32 = 7;
const DROP: u32 = 8;
const CARET: u32 = 9;
const LAST_VISIBLE: u32 = 10;
/// TVE_COLLAPSE・TVE_EXPAND・TVE_TOGGLE と COLLAPSERESET。
const COLLAPSE: u32 = 1;
const EXPAND: u32 = 2;
const TOGGLE: u32 = 3;
const RESET: u32 = 0x8001;
/// 名前の欄の左右の余白の合計。
const PADDING: i32 = 4;
/// 名前の長さの上限。
const TEXT_LIMIT: usize = 260;

/// 画像の一覧の大きさ `packed` が届いた。無い一覧 (大きさ 0) と測っていない大きさは拒む。
pub(super) fn listed(state: View<'_>, message: Message, packed: u32) -> Stepped {
    let control = held(state.trees, message.hwnd)?;
    let images = Images::unpacked(message.lparam, SizeWord(packed));
    let Ok(old) = control.tree.metrics.set_images(Some(images)) else {
        return refused(Comctl32Case::TreeMessage);
    };
    Ok(Step::Ask(Call::Facts(message.hwnd), Next::Refit(message.hwnd, old)))
}

/// I_IMAGENONE。
const NO_IMAGE: i32 = -2;

/// 項目に持てる画像の番号。I_IMAGECALLBACK とその他の負の番号は測っていない。
const fn picture_number(number: i32) -> Option<i32> {
    if number >= 0 || number == NO_IMAGE { Some(number) } else { None }
}

/// TVM_GETNEXTITEM の答え。
fn neighbour(tree: &Tree, kind: u32, from: u32) -> Result<Option<ItemId>, Halt> {
    let from = messages::item_of(from);
    let near = |from: Option<ItemId>| match from.filter(|item| tree.node(*item).is_some()) {
        Some(item) => Ok(item),
        None => refused(Comctl32Case::TreeMissing),
    };
    let row = |step: fn(usize) -> Option<usize>| -> Result<Option<ItemId>, Halt> {
        let item = near(from)?;
        let rows = tree.rows();
        let at = rows.iter().position(|other| *other == item);
        Ok(at.and_then(step).and_then(|at| rows.get(at).copied()))
    };
    Ok(match kind {
        NEXT_ROOT => tree.roots().first().copied(),
        NEXT => tree.sibling(near(from)?, Side::Next),
        PREVIOUS => tree.sibling(near(from)?, Side::Previous),
        PARENT => tree.node(near(from)?).and_then(super::super::Node::parent),
        CHILD => tree.node(near(from)?).and_then(|node| node.children().first().copied()),
        FIRST_VISIBLE => tree.first_visible(),
        NEXT_VISIBLE => row(|at| at.checked_add(1))?,
        PREVIOUS_VISIBLE => row(|at| at.checked_sub(1))?,
        DROP => tree.drop_target(),
        CARET => tree.caret(),
        LAST_VISIBLE => tree.rows().last().copied(),
        _ => return refused(Comctl32Case::TreeMessage),
    })
}

/// 手順を進める。
fn run(state: View<'_>, message: Message, facts: Facts, flow: Flow) -> Stepped {
    notify::advance(state, Running { hwnd: message.hwnd, flow, after: After::Flow }, facts, 0)
}

/// TVM_* を扱う。
pub(super) fn message(mut state: View<'_>, message: Message, facts: Facts) -> Stepped {
    let Message { hwnd, message: number, wparam, lparam, .. } = message;
    if number == tvm::INSERT {
        return read_insert(state, message, facts.word);
    }
    if number == tvm::SET_ITEM {
        return write::set(state, message, facts.word);
    }
    let control = held(state.trees, hwnd)?;
    let client = messages::area(facts);
    let tree = &mut control.tree;
    let item = messages::item_of(lparam).filter(|item| tree.node(*item).is_some());
    let target = |item: Option<ItemId>| match item {
        Some(item) => Ok(item),
        None => refused(Comctl32Case::TreeMissing),
    };
    let flow = match number {
        tvm::DELETE => measured(tree.delete(if lparam == 0 || lparam == ROOT { None } else { Some(target(item)?) }))?,
        tvm::EXPAND => {
            let item = target(item)?;
            match wparam {
                COLLAPSE => measured(tree.fold(item, Fold::Collapse, Action::Message))?,
                EXPAND => measured(tree.fold(item, Fold::Expand, Action::Message))?,
                TOGGLE => {
                    let open = tree.node(item).is_some_and(|node| node.state() & super::super::EXPANDED != 0);
                    let way = if open { Fold::Collapse } else { Fold::Expand };
                    measured(tree.fold(item, way, Action::Message))?
                }
                RESET => measured(tree.reset(item))?,
                _ => return refused(Comctl32Case::TreeMessage),
            }
        }
        tvm::SELECT => match wparam {
            // 消えた項目の番号は 0 を答える (guest/treeview.golden の select.grape.hidden)。
            CARET if lparam != 0 && item.is_none() => return done(0),
            CARET => measured(tree.select(item, Action::Message))?,
            FIRST_VISIBLE => {
                let item = target(item)?;
                let row = tree.rows().iter().position(|row| *row == item);
                let Some(row) = row else {
                    return refused(Comctl32Case::TreeMessage);
                };
                tree.scroll_to(row, client);
                Flow::answered(1)
            }
            DROP => {
                tree.aim(item);
                Flow::answered(1)
            }
            _ => return refused(Comctl32Case::TreeMessage),
        },
        tvm::ENSURE => measured(tree.ensure(target(item)?))?,
        tvm::SORT => {
            if wparam != 0 {
                return refused(Comctl32Case::TreeMessage);
            }
            let parent = if lparam == 0 || lparam == ROOT { None } else { Some(target(item)?) };
            match tree.sort(parent) {
                Ok(sorted) => Flow::answered(u32::from(sorted)),
                Err(crate::tree::Refusal::UnmeasuredOrder) => return refused(Comctl32Case::TreeOrder),
                Err(crate::tree::Refusal::NoItem | crate::tree::Refusal::NotSibling | crate::tree::Refusal::Exhausted) => return refused(Comctl32Case::TreeMissing),
            }
        }
        tvm::SET_INDENT => {
            tree.metrics.set_indent(wparam.cast_signed());
            Flow::answered(0)
        }
        tvm::SET_HEIGHT => {
            let Some(old) = tree.metrics.set_height(wparam.cast_signed()) else {
                return refused(Comctl32Case::TreeMessage);
            };
            Flow::answered(old.cast_unsigned())
        }
        // TVSIL_STATE の一覧は測っていない。
        tvm::SET_IMAGE_LIST => {
            if wparam != 0 {
                return refused(Comctl32Case::TreeMessage);
            }
            if lparam != 0 {
                return Ok(Step::Ask(Call::ImageSize(lparam), Next::Listed(message)));
            }
            let Ok(old) = tree.metrics.set_images(None) else {
                return refused(Comctl32Case::TreeMessage);
            };
            return Ok(Step::Ask(Call::Facts(hwnd), Next::Refit(hwnd, old)));
        }
        tvm::GET_IMAGE_LIST => {
            if wparam != 0 {
                return refused(Comctl32Case::TreeMessage);
            }
            return done(tree.metrics.images.map(|images| images.list).absent(Absent::Unset, 0));
        }
        tvm::GET_COUNT => return done(count(tree.count())),
        tvm::GET_INDENT => return done(tree.metrics.indent.cast_unsigned()),
        tvm::GET_HEIGHT => return done(tree.metrics.height.cast_unsigned()),
        tvm::VISIBLE_COUNT => return done(count(tree.page(client))),
        tvm::GET_NEXT => return done(wire::handle(neighbour(tree, wparam, lparam)?)),
        tvm::GET_STATE => {
            let item = target(messages::item_of(wparam).filter(|item| tree.node(*item).is_some()))?;
            let state = tree.node(item).map(|node| node.state() & lparam);
            return done(state.absent(Absent::NotFound, 0));
        }
        tvm::GET_SEARCH => {
            let mut bytes = control.search().to_vec();
            let length = bytes.len();
            bytes.push(0);
            state.guest.write(va(lparam), &bytes)?;
            return done(count(length));
        }
        tvm::GET_RECT => {
            let [word] = words::<1>(&mut state.guest, lparam)?;
            let item = target(messages::item_of(word).filter(|item| tree.node(*item).is_some()))?;
            let width = tree.text_width(item);
            let rect = if wparam == 0 { tree.row_rect(item, client) } else { tree.text_rect(item, width) };
            let Some(rect) = rect else {
                return done(0);
            };
            put(&mut state.guest, lparam, &[rect.left, rect.top, rect.right, rect.bottom].map(i32::cast_unsigned))?;
            return done(1);
        }
        tvm::HIT_TEST => {
            let [x, y] = words::<2>(&mut state.guest, lparam)?;
            let at = Point { x: x.cast_signed(), y: y.cast_signed() };
            let found = tree.hit(at, client, |item| tree.text_width(item));
            let Some(found) = found else {
                return refused(Comctl32Case::TreeMessage);
            };
            let flags = if found.flags == hit::ABOVE { hit::ABOVE } else { found.flags };
            put(&mut state.guest, lparam.wrapping_add(8), &[flags])?;
            // TVHITTESTINFO の hItem は、番地の幅の境目に置く。
            let (item_at, words) = match facts.word {
                Word::Narrow => (12, vec![wire::handle(found.item)]),
                Word::Wide => (16, vec![wire::handle(found.item), 0]),
            };
            put(&mut state.guest, lparam.wrapping_add(item_at), &words)?;
            return done(wire::handle(found.item));
        }
        tvm::GET_ITEM => return get(state, message, facts),
        _ => return refused(Comctl32Case::TreeMessage),
    };
    run(state, message, facts, flow)
}

