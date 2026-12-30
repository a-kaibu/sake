//! オブジェクトの種類の証明。Windows 実機との照合は guest/d3d8init.c の縦断試験。

use sake_ordered::BTreeMap;

use super::{Face, Kind, Level};
use crate::d3d8::buffer::Buffer;
use sake_d3d9_core::d3d8::chain::Chain;
use crate::d3d8::image::{Image, Place, Shape};
use crate::d3d8::texture::{Layout, Texture};
use sake::guest::Va;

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
