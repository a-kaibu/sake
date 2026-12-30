//! 試験の、オブジェクトの表とゲストのメモリ。

use sake_ordered::BTreeMap;
use sake_raster::geom::Size;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::bits::A8R8G8B8;
use super::calling::Calling;
use super::device::Device;
use super::image::{Image, POOL_DEFAULT, Pixels};
use super::object::{Buffer, Kind, Private, Surface, VolumeLevel};
use super::state::State;
use super::surface::Shape;
use super::texture::{Form, Request, Texture};
use crate::common::table::{Object, Table};

pub(super) const DEVICE: u32 = 1;
pub(super) const AT: u32 = 0x1000;
/// 読み書きできない番地。
pub(super) const NOWHERE: u32 = 8;
/// テクスチャと面の画素の先頭。
pub(super) const MEMORY: u32 = 0x3000;
const LENGTH: usize = 0x3000;

/// 装置を一つ持つ表と、`AT` からの 0 のメモリ。
pub(super) struct World {
    pub(super) objects: Table<Kind, Private>,
    pub(super) env: BTreeMap<u32, u8>,
}

impl World {
    /// 装置と、装置の持つ参照 1 の `others` の物。
    pub(super) fn with<const N: usize>(others: [(u32, Kind); N]) -> World {
        let state = State::new(false, Size { width: 4, height: 4 });
        let device = Device { factory: 9, creation: [0; 4], chain: 9, depth: None, target: 9, clip_status: [0; 2], palettes: BTreeMap::new(), gamma: Box::default(), implied: BTreeMap::new(), counting: BTreeMap::new(), state, lost: false, used_interval_one: false };
        let mut objects: Table<Kind, Private> = std::iter::once((DEVICE, Object::new(1, None, Kind::Device(Box::new(device))))).collect();
        objects.extend(others.into_iter().map(|(at, kind)| {
            let owner = kind.owner();
            (at, Object::new(1, owner, kind))
        }));
        World { objects, env: (AT..).take(LENGTH).map(|at| (at, 0)).collect() }
    }

    /// 装置と、番地 `at` のインデックスのバッファを持つ表。
    pub(super) fn indexed(at: u32) -> World {
        World::with([(at, Kind::IndexBuffer(buffer(0)))])
    }

    pub(super) fn lent(&mut self) -> Calling<'_> {
        Calling { objects: &mut self.objects, guest: Guest::sole(&mut self.env) }
    }

    pub(super) fn put(&mut self, at: u32, words: &[u32]) {
        crate::testing::put(&mut self.env, at, words);
    }

    pub(super) fn word(&mut self, at: u32) -> u32 {
        crate::testing::word(self.lent().guest, at)
    }

    /// `at` からの `N` 語。
    pub(super) fn words<const N: usize>(&mut self, at: u32) -> [u32; N] {
        super::calling::read_words(&mut self.lent().guest, Va::new(at)).expect("読める番地")
    }

    /// 装置の持つ参照 1 の物を番地 `at` に足す。
    pub(super) fn add(&mut self, at: u32, kind: Kind) {
        let owner = kind.owner();
        self.objects.insert(at, Object::new(1, owner, kind));
    }

    pub(super) fn refs(&self, at: u32) -> Option<u32> {
        self.objects.get(&at).map(|object| object.refs)
    }
}

/// 装置の、置き場所 `pool` の 16 バイトのバッファ。
pub(super) fn buffer(pool: u32) -> Buffer {
    Buffer { device: DEVICE, length: 16, usage: 0, form: 0, pool, base: Va::new(0x9000) }
}

/// 装置の、使い道 `usage` の 4×4 の DEFAULT の面。
pub(super) fn surface(usage: u32) -> Kind {
    let shape = Shape { format: A8R8G8B8, usage, pool: POOL_DEFAULT, width: 4, height: 4, depth: 1 };
    Kind::Surface(Surface::Own { device: DEVICE, image: Image::hosted(shape).expect("面の大きさ") })
}

/// 装置と、番地 `at` の置き場所 `pool`・使い道 `usage` の 1 段のテクスチャと、次の番地のその段の面を持つ表。
pub(super) fn textured(at: u32, pool: u32, usage: u32) -> World {
    let shape = Shape { format: A8R8G8B8, usage, pool, width: 4, height: 4, depth: 1 };
    let request = Request { form: Form::Flat, shape, levels: 1 };
    let texture = Texture::new((DEVICE, None), request, vec![Image::hosted(shape).expect("面の大きさ")]);
    let level = Kind::Surface(Surface::Level { texture: at, face: 0, level: 0 });
    World::with([(at, Kind::Texture(texture)), (at.wrapping_add(1), level)])
}

/// 画素をゲストのメモリの `base` に置いた、4×4 の面。
fn backed(pool: u32, usage: u32, depth: u32, base: u32) -> (Shape, Image) {
    let shape = Shape { format: A8R8G8B8, usage, pool, width: 4, height: 4, depth };
    (shape, Image::new(shape, Pixels::Guest(Va::new(base))))
}

/// ゲストのメモリの `base` に画素を置いた、装置の面。
pub(super) fn plain(pool: u32, base: u32) -> Kind {
    Kind::Surface(Surface::Own { device: DEVICE, image: backed(pool, 0, 1, base).1 })
}

/// 画素をゲストのメモリの `base` に置いた、形 `form` の 1 段のテクスチャ。
pub(super) fn guest_texture(form: Form, pool: u32, usage: u32, base: u32) -> Kind {
    let depth = if form == Form::Volume { 2 } else { 1 };
    let (shape, image) = backed(pool, usage, depth, base);
    let images = core::iter::once(image).chain((1..form.faces()).map(|_| backed(pool, usage, depth, base).1)).collect();
    Kind::Texture(Texture::new((DEVICE, Some(Va::new(base))), Request { form, shape, levels: 1 }, images))
}

/// 装置と、番地 `at` の 1 段のテクスチャ (形 `form`、画素は `MEMORY`) と、次の番地のその段のオブジェクトを持つ表。
pub(super) fn locked_texture(at: u32, form: Form, pool: u32, usage: u32) -> World {
    let level = if form == Form::Volume { Kind::Volume(VolumeLevel { texture: at, level: 0 }) } else { Kind::Surface(Surface::Level { texture: at, face: 0, level: 0 }) };
    World::with([(at, guest_texture(form, pool, usage, MEMORY)), (at.wrapping_add(1), level)])
}

pub(super) fn answer(value: u32) -> Result<Answer, Halt> {
    Ok(Answer::new(value))
}
