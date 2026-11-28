//! 番地の重なり: 値を (基底, 定数) に分け、同じ基底の番地どうしの重なりを定数の差で決める。
//!
//! 値 `v` を `基底 + 定数` (32 ビットで回る) と見る。定数との足し算・引き算を辿り、辿れない値は
//! それ自身を基底とする。基底の違う番地どうしは重なりうると見る。

use alloc::vec::Vec;

use crate::ir::{Bin, Effect, Node, Value};

/// 値の (基底, 定数)。基底が無ければ定数の値。
pub(crate) type Offset = (Option<Value>, u32);

/// 値ごとの (基底, 定数)。値は前の値だけを使うので、前から一度見て決まる。
pub(crate) fn offsets(nodes: &[Node]) -> Vec<Offset> {
    let mut out: Vec<Offset> = Vec::with_capacity(nodes.len());
    for (at, node) in nodes.iter().enumerate() {
        let own = (Some(Value(u32::try_from(at).unwrap_or(u32::MAX))), 0);
        let get = |out: &Vec<Offset>, value: Value| (value.index() < at).then(|| out.get(value.index()).copied()).flatten();
        let constant = |out: &Vec<Offset>, value: Value| match get(out, value) {
            Some((None, k)) => Some(k),
            Some((Some(_), _)) | None => None,
        };
        let offset = match *node {
            Node::Const(k) => (None, k),
            Node::Bin(Bin::Add, a, b) => match (get(&out, a), constant(&out, b), constant(&out, a), get(&out, b)) {
                (Some((base, x)), Some(k), _, _) | (_, _, Some(k), Some((base, x))) => (base, x.wrapping_add(k)),
                _other => own,
            },
            Node::Bin(Bin::Sub, a, b) => match (get(&out, a), constant(&out, b)) {
                (Some((base, x)), Some(k)) => (base, x.wrapping_sub(k)),
                _other => own,
            },
            Node::Input(_) | Node::Load(_) | Node::Bin(..) | Node::Select(..) => own,
        };
        out.push(offset);
    }
    out
}

/// 値の (基底, 定数)。分からない値は、それ自身を基底とする。
fn offset(offsets: &[Offset], value: Value) -> Offset {
    offsets.get(value.index()).copied().unwrap_or((Some(value), 0))
}

/// 二つの値が必ず等しいと分かるか。
pub(crate) fn same(offsets: &[Offset], a: Value, b: Value) -> bool {
    a == b || offset(offsets, a) == offset(offsets, b)
}

/// `a` から `wa` バイトと `b` から `wb` バイトが重ならないと分かるか。
pub(crate) fn disjoint(offsets: &[Offset], a: Value, wa: u32, b: Value, wb: u32) -> bool {
    let ((base_a, at_a), (base_b, at_b)) = (offset(offsets, a), offset(offsets, b));
    base_a == base_b && at_b.wrapping_sub(at_a) >= wa && at_a.wrapping_sub(at_b) >= wb
}

/// 読み出しの値と同じ値の、前の作用。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Earlier {
    /// 同じ番地・同じ幅の前の読み出しの作用。
    Load(usize),
    /// 同じ番地・同じ幅の前の書き込みが書いた値 (書いた幅の外のビットを含む。読む値はその下位の幅)。
    Store(Value),
}

/// 読み出しの作用 `k` が、前の同じ番地・同じ幅の読み出しか書き込みと同じ値を読むと分かれば、その
/// 作用。間に重なりうる書き込みがあれば `None`。
pub(crate) fn earlier(nodes: &[Node], effects: &[Effect], k: usize) -> Option<Earlier> {
    let offsets = offsets(nodes);
    let Some(Effect::Load { width, addr }) = effects.get(k).copied() else { return None };
    for (j, effect) in effects.get(..k)?.iter().enumerate().rev() {
        match *effect {
            Effect::Load { width: w, addr: at } => {
                if w == width && same(&offsets, at, addr) {
                    return Some(Earlier::Load(j));
                }
            }
            Effect::Store { width: w, addr: at, value } => {
                if w == width && same(&offsets, at, addr) {
                    return Some(Earlier::Store(value));
                }
                if !disjoint(&offsets, at, w.bytes(), addr, width.bytes()) {
                    return None;
                }
            }
        }
    }
    None
}

/// 読み出しの作用 `k` が読むと分かる、前の書き込みの値 (前の読み出しを辿る)。
pub(crate) fn stored(nodes: &[Node], effects: &[Effect], k: usize) -> Option<Value> {
    match earlier(nodes, effects, k)? {
        Earlier::Store(value) => Some(value),
        Earlier::Load(j) => stored(nodes, effects, j),
    }
}
