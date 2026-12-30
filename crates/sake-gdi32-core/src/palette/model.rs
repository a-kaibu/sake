//! パレットの関数の試験の表とゲストのメモリ。

use std::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use sake_ordered::BTreeMap;
use sake_winapi::guest::Guest;
use sake_winapi::step::{Answer, Halt};

use super::system::Depths;
use super::{PaletteOrigin, Palettes, Selection, Table};
use crate::dc::Hgdi;
use crate::state::Surface;

/// 既定のビットマップと標準のパレットのハンドル。
pub const DEFAULT_BITMAP: Hgdi = Hgdi(21);
pub const DEFAULT_PALETTE: Hgdi = Hgdi(15);
/// 始めに描く先が画面の DC と、既定でないビットマップの DC。
pub const SCREEN_DC: Hgdi = Hgdi(500);
pub const MEMORY_DC: Hgdi = Hgdi(501);

/// ゲストのメモリ (書いた所だけ読める)。
pub type Bytes = BTreeMap<u32, u8>;

pub fn put(memory: &mut Bytes, at: u32, bytes: &[u8]) {
    memory.extend((at..).zip(bytes.iter().copied()));
}

pub fn process() -> ProcessId {
    ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1))
}

/// パレットと DC だけの表。
pub struct Model {
    pub palettes: BTreeMap<Hgdi, Vec<u32>>,
    pub chosen: Hgdi,
    pub next: u32,
}

impl Default for Model {
    fn default() -> Self {
        Self { palettes: BTreeMap::from([(DEFAULT_PALETTE, (0..20).collect())]), chosen: DEFAULT_PALETTE, next: 100 }
    }
}

impl Table for Model {
    fn entries(&self, handle: Hgdi) -> Option<&[u32]> {
        self.palettes.get(&handle).map(Vec::as_slice)
    }

    fn entries_mut(&mut self, handle: Hgdi) -> Option<&mut Vec<u32>> {
        self.palettes.get_mut(&handle)
    }

    fn is_stock(&self, handle: Hgdi) -> bool {
        handle == DEFAULT_PALETTE || handle == DEFAULT_BITMAP
    }

    fn is_object(&self, handle: Hgdi) -> bool {
        self.palettes.contains_key(&handle) || handle == SCREEN_DC || handle == MEMORY_DC
    }

    fn add(&mut self, entries: Vec<u32>, _: PaletteOrigin) -> Option<Hgdi> {
        self.next = self.next.saturating_add(1);
        self.palettes.insert(Hgdi(self.next), entries);
        Some(Hgdi(self.next))
    }

    fn swap(&mut self, Selection { dc, palette }: Selection) -> Option<Hgdi> {
        (dc == SCREEN_DC || dc == MEMORY_DC).then(|| std::mem::replace(&mut self.chosen, palette))
    }

    fn surface(&self, dc: Hgdi) -> Option<Surface> {
        match dc {
            SCREEN_DC => Some(Surface::Screen),
            MEMORY_DC => Some(Surface::Bitmap(Hgdi(900))),
            _ => None,
        }
    }

    fn default_bitmap(&self) -> Hgdi {
        DEFAULT_BITMAP
    }

    fn default_palette(&self) -> Hgdi {
        DEFAULT_PALETTE
    }

    fn default_entries(&self) -> &[u32] {
        &[7; 20]
    }

    fn halftone_entries(&self) -> &[u32] {
        &[9; 256]
    }

    fn canvas(&self, dc: Hgdi) -> Option<(Depths<'_>, Hgdi)> {
        self.surface(dc).map(|_| (Depths::True, self.chosen))
    }
}

/// 表とメモリを借りて関数を呼ぶ。止まれば試験の失敗。
pub fn call<A>(table: &mut Model, memory: &mut Bytes, handler: fn(Palettes<'_>, A) -> Result<Answer, Halt>, args: A) -> u32 {
    let answer = handler(Palettes { table, guest: Guest::new(memory, process()) }, args);
    answer.expect("答え").value
}
