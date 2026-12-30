//! 面・色表・クリッパの関数の試験が使う、表とメモリ。

use sake_ordered::BTreeMap;
use sake_raster::geom::Size;
use sake_raster::surface::plane::{Format, Plane};
use sake_winapi::args::ComObject;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;

use super::Surfaces;
use crate::faces::SurfaceVersion;
use crate::objects::{Kind, Object, Table};
use crate::planes::Owner;
use crate::surface::{Surface, Traits};
use crate::wire::{Caps2, PixelFormat};

/// 呼び出し先のオブジェクトの番地。
pub(crate) const THIS: ComObject = ComObject(0x40);
/// 鍵・データ・大きさ・出力先に使う番地。
pub(crate) const KEY: Va = Va::new(0x100);
pub(crate) const DATA: Va = Va::new(0x200);
pub(crate) const SIZE: Va = Va::new(0x300);
pub(crate) const OUT: Va = Va::new(0x400);

/// 性質 `caps` の小さい面。
pub(crate) fn surface(caps: u32, version: SurfaceVersion) -> Surface {
    let traits = Traits { caps: Caps2 { caps, ..Caps2::default() }, described: PixelFormat { bits: 32, ..PixelFormat::default() }, mipmaps: None, key: None, stage: None, kept: 0 };
    let plane = Plane::surface(Size { width: 4, height: 2 }, Format::Rgb32).unwrap();
    Surface::new(Owner::borrowed(0), traits, plane, None, version)
}

/// 番地 [`THIS`] に `kind` だけを持つ表。
pub(crate) fn table(kind: Kind) -> Table {
    let mut table = Table::default();
    table.objects.insert(THIS.0, Object { refs: 1, kind, serial: 0 });
    table
}

/// 番地 0x100 から 0x500 を持つ、0 で埋めたメモリ。
pub(crate) fn memory() -> BTreeMap<u32, u8> {
    (0x100..0x500).map(|at| (at, 0)).collect()
}

/// 表とメモリを借りて `call` を呼ぶ。
pub(crate) fn run<T>(table: &mut Table, memory: &mut BTreeMap<u32, u8>, call: impl FnOnce(Surfaces<'_>) -> Result<T, Halt>) -> Result<T, Halt> {
    call(Surfaces { table, guest: Guest::sole(memory) })
}

/// 番地 `at` の語。
pub(crate) fn word(memory: &mut BTreeMap<u32, u8>, at: Va) -> u32 {
    u32::from_le_bytes(Guest::sole(memory).read(at).unwrap())
}

/// 番地 `at` へ書く。
pub(crate) fn poke(memory: &mut BTreeMap<u32, u8>, at: Va, bytes: &[u8]) {
    Guest::sole(memory).write(at, bytes).unwrap();
}
