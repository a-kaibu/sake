//! 尋ねる方法の試験が使う、表とゲストのメモリ。

use crate::watches::Watches;
use crate::object::chain::pacing::Queue;
use sake_winapi::args::Hwnd;
use crate::describe::buffer;
use crate::object::parts::Memory;
use sake_raster::shading::contents::Contents;
use sake_ordered::BTreeMap;

use super::Kind;
use super::child::Child;
use super::describing::Described;
use super::device::Device;
use crate::faces::Face;
use crate::gate::Gate;
use crate::lives::{Id, Objects};
use sake_winapi::guest::Guest;

/// 尋ねる相手の面。
pub(super) const THIS: u32 = 0x1000;
/// 出力先。
pub(super) const OUT: u32 = 0x2000;
/// 出力先の後ろの、長さを渡す語。
pub(super) const ROOM: u32 = 0x3000;

/// `kind` を面 [`THIS`] に持つ表。
pub(super) fn table(kind: Kind) -> Objects<Kind> {
    let mut objects = Objects::default();
    let id = objects.place(kind, Vec::new(), Vec::new()).expect("オブジェクト");
    objects.show(id, Face::Main, THIS).expect("面");
    objects
}

/// 書ける番地を [`OUT`] と [`ROOM`] に持つメモリ。0xAA は書かれなかった所の印。
pub(super) fn memory(room: u32) -> BTreeMap<u32, u8> {
    let mut memory: BTreeMap<u32, u8> = (0..400).map(|at| (OUT.checked_add(at).expect("番地"), 0xAA)).collect();
    for (at, byte) in (ROOM..).zip(room.to_le_bytes()) {
        memory.insert(at, byte);
    }
    memory
}

/// [`OUT`] から書かれた語。
pub(super) fn words(memory: &BTreeMap<u32, u8>) -> Vec<u32> {
    let bytes: Vec<u8> = memory.range(OUT..ROOM).map(|(_, byte)| *byte).collect();
    let mut words: Vec<u32> = bytes.as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word)).collect();
    while words.last() == Some(&0xAAAA_AAAA) {
        words.pop();
    }
    words
}

/// 読むだけの方法の借用。
pub(super) fn described<'a>(objects: &'a Objects<Kind>, memory: &'a mut BTreeMap<u32, u8>) -> Described<'a> {
    Described { objects, guest: Guest::sole(memory) }
}

/// D3D11 の装置の種類。
pub(super) fn a_device() -> Kind {
    Kind::Device(Box::new(Device { level: 0xB000, flags: 0, raise: 0, urgency: 0, latency: 3, ten: None, protected: None, gate: Gate::default() }))
}

/// 装置と、その直ちの文脈と D3D10 の状態のための二つ目の文脈。装置は面 [`THIS`] (主な面) と [`ROOM`] (ID3D10Device の面)。
pub(super) fn contexts(ten: Option<u32>) -> (Objects<Kind>, Id, Id) {
    let mut objects = Objects::default();
    let device = Device { level: 0xB000, flags: 0, raise: 0, urgency: 0, latency: 3, ten, protected: None, gate: Gate::default() };
    let device = objects.place(Kind::Device(Box::new(device)), Vec::new(), Vec::new()).expect("装置");
    let context = |objects: &mut Objects<Kind>| objects.place(Kind::Child(Child::Context(Box::default())), vec![device], Vec::new()).expect("文脈");
    let first = context(&mut objects);
    objects.keep(device, first).expect("直ちの文脈を持つ");
    let second = context(&mut objects);
    objects.keep(device, second).expect("二つ目の文脈を持つ");
    objects.show(device, Face::Main, THIS).expect("装置の面");
    objects.show(device, Face::Device10, ROOM).expect("ID3D10Device の面");
    (objects, first, second)
}

/// 装置 (面 [`THIS`]) の子の、旗 `misc` の 256 バイトのバッファを面 `at` に置く。
pub(super) fn a_buffer(objects: &mut Objects<Kind>, at: u32, misc: u32) -> Id {
    let device = objects.id(THIS).expect("装置");
    let mut made = buffer([256, 0, 0, 0, 0, 0]).expect("バッファ").holding(Memory::Host(Contents::of(vec![0; 256])));
    made.misc = misc;
    let id = objects.place(Kind::Child(Child::Resource(Box::new(made))), vec![device], Vec::new()).expect("資源");
    objects.show(id, Face::Main, at).expect("面");
    id
}

/// 中の寸法が `size` の RGBA の裏の面を持つ鎖を面 [`THIS`] に持つ表。
pub(super) fn a_swap_chain([width, height]: [u32; 2]) -> Objects<Kind> {
    let desc = [width, height, 0x1C, 0, 1, 0, 0x20, 1, 0, 0, 0, 0];
    let mut objects = Objects::default();
    let device = objects.place(a_device(), Vec::new(), Vec::new()).expect("装置");
    let chain = Kind::SwapChain(Box::new(crate::object::Chain { window: Hwnd(7), desc, full: [0, 1, 0, 0, 1], presents: 0, queued: Queue::default(), restore: None }));
    let chain = objects.place(chain, vec![device], Vec::new()).expect("鎖");
    objects.show(chain, Face::Main, THIS).expect("面");
    let resource = crate::object::chain::founding::chain_buffer(crate::object::chain::founding::Backing { size: [width, height], format: 0x1C, bind: 0x20, samples: 1 }).expect("裏の面");
    let buffer = objects.place(Kind::Child(Child::Resource(Box::new(resource))), vec![chain], Vec::new()).expect("裏の面");
    objects.keep(chain, buffer).expect("持たせる");
    objects
}

/// 知らせと鎖の方法の借用。
pub(super) fn watching<'a>(objects: &'a mut Objects<Kind>, memory: &'a mut BTreeMap<u32, u8>) -> crate::object::watching::Watching<'a> {
    crate::object::watching::Watching { objects, guest: Guest::sole(memory) }
}

/// 番号 `index` のアダプタの装置の、面 [`THIS`] の鎖の表。`windowed` は全画面の説明の Windowed。
pub(super) fn a_chain_on(index: usize, windowed: u32, presents: u32) -> Objects<Kind> {
    let mut objects = Objects::default();
    let adapter = objects.place(Kind::Adapter { index, watches: Watches::default() }, Vec::new(), Vec::new()).expect("アダプタ");
    let device = objects.place(a_device(), vec![adapter], Vec::new()).expect("装置");
    let chain = crate::object::Chain { window: Hwnd(5), desc: [640, 480, 28, 0, 1, 0, 32, 2, 0, 3, 0, 9], full: [60, 1, 0, 0, windowed], presents, queued: Queue::default(), restore: None };
    let chain = objects.place(Kind::SwapChain(Box::new(chain)), vec![device], Vec::new()).expect("鎖");
    objects.show(chain, Face::Main, THIS).expect("面");
    objects
}
