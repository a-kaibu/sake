//! オブジェクトの種類と参照の数の証明。Windows 実機との照合は guest/d3d8init.c・d3d8state.c の縦断試験。

use std::collections::BTreeMap;

use super::{Face, Kind, Level, Lowered, Object};
use crate::win::d3d8::buffer::Buffer;
use crate::win::d3d8::chain::Chain;
use crate::win::d3d8::image::{Image, Place, Shape};
use crate::win::d3d8::texture::{Layout, Texture};
use crate::guest::Va;

/// 装置の他の種類のどれか。
fn any_kind() -> Kind {
    let level = Level { texture: kani::any(), index: kani::any() };
    let texture = |layout| Kind::Texture(Texture { layout, levels: kani::any(), images: Vec::new(), memory: None, lod: kani::any(), dirty: Vec::new(), handed: BTreeMap::new() });
    let buffer = Buffer { usage: kani::any(), pool: kani::any(), length: kani::any(), form: kani::any(), base: Va::new(kani::any()) };
    match kani::any::<u8>() % 10 {
        0 => Kind::Factory,
        1 => Kind::Chain(Chain::default()),
        2 => Kind::Surface(Image::new(Shape { format: kani::any(), usage: kani::any(), pool: kani::any(), samples: kani::any(), width: kani::any(), height: kani::any(), depth: 1 }, Place::Depth(Vec::new()))),
        3 => Kind::Level(level),
        4 => Kind::Volume(level),
        5 => texture(Layout::Flat),
        6 => texture(Layout::Cube),
        7 => texture(Layout::Volume),
        8 => Kind::Vertices(buffer),
        _ => Kind::Indices(buffer),
    }
}

/// どの種類も自分のインターフェイスを得る。
#[kani::proof]
#[kani::unwind(1)]
fn d3d8_kind_interfaces() {
    let kind = any_kind();
    let own = match &kind {
        Kind::Factory => Face::Factory,
        Kind::Chain(_) => Face::Chain,
        Kind::Surface(_) | Kind::Level(_) => Face::Surface,
        Kind::Volume(_) => Face::Volume,
        Kind::Texture(texture) => Face::Texture(texture.layout),
        Kind::Vertices(_) => Face::Vertices,
        Kind::Indices(_) => Face::Indices,
        Kind::Device(_) => Face::Device,
    };
    assert_eq!(kind.face(), own);
    std::mem::forget(kind);
}

/// インターフェイスのどれか。
fn any_face() -> Face {
    match kani::any::<u8>() % 10 {
        0 => Face::Factory,
        1 => Face::Device,
        2 => Face::Chain,
        3 => Face::Surface,
        4 => Face::Volume,
        5 => Face::Texture(Layout::Flat),
        6 => Face::Texture(Layout::Cube),
        7 => Face::Texture(Layout::Volume),
        8 => Face::Vertices,
        _ => Face::Indices,
    }
}

/// 見分けの GUID は一つから三つ。初めの GUID が同じなのは、同じインターフェイスだけ。
#[kani::proof]
#[kani::unwind(1)]
fn d3d8_kind_identities() {
    let (one, other) = (any_face(), any_face());
    let (ones, others) = (one.identities(), other.identities());
    assert!((1..=3).contains(&ones.len()) && (1..=3).contains(&others.len()));
    assert_eq!(ones[0][0] == others[0][0], one == other);
}

/// AddRef は一つ増やし、あふれれば変えない。Release は一つ減らし、0 なら変えない。0 と 1 の間を渡るときだけ持ち主の参照が動き、
/// 参照も留めも無くなると消える。
#[kani::proof]
#[kani::unwind(1)]
fn d3d8_reference_counts() {
    let (refs, pins, owner): (u32, u32, Option<u32>) = (kani::any(), kani::any(), kani::any());
    let mut object = Object { refs, pins, owner, private: BTreeMap::new(), priority: 0, kind: Kind::Factory };
    if kani::any() {
        assert_eq!(object.raise(), refs.checked_add(1).map(|more| (more, owner.filter(|_| refs == 0))));
        assert_eq!(object.refs, refs.saturating_add(1));
    } else {
        let expected = refs.checked_sub(1).map(|left| Lowered { refs: left, gone: left == 0 && pins == 0, owner: owner.filter(|_| left == 0) });
        assert_eq!(object.lower(), expected);
        assert_eq!(object.refs, refs.saturating_sub(1));
    }
    assert_eq!(object.pins, pins);
    std::mem::forget(object);
}
