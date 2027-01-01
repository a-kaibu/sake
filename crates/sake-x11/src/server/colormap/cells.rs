//! 色の表の欄を接続が確保した数と、欄を放す・書き換える要求。順と答えは Xorg の `dix/colormap.c`。
//!
//! 画面は TrueColor なので、欄は書き換えられない。確保した数は、`FreeColors` が放せる画素を決める。

use sake_ordered::BTreeMap as Map;

use super::super::{Client, Code, Fail, Server};
use crate::wire::Fields;

/// 赤・緑・青の欄。画素の色の面の順。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Channel {
    Red,
    Green,
    Blue,
}

impl Channel {
    const ALL: [Channel; 3] = [Channel::Red, Channel::Green, Channel::Blue];

    /// この色の欄の番号。
    const fn of(self, pixel: u32) -> u8 {
        let [blue, green, red, _] = pixel.to_le_bytes();
        match self {
            Channel::Red => red,
            Channel::Green => green,
            Channel::Blue => blue,
        }
    }

    const fn mask(self) -> u32 {
        match self {
            Channel::Red => 0x00FF_0000,
            Channel::Green => 0x0000_FF00,
            Channel::Blue => 0x0000_00FF,
        }
    }
}

/// 色の面の全部のビット。
const COLOURS: u32 = 0x00FF_FFFF;

/// 確保した欄を指す鍵: 表の番号、接続、色、欄の番号。
type Cell = (u32, Client, Channel, u8);

#[derive(Debug, Default)]
pub(in super::super) struct Cells(Map<Cell, u32>);

impl Cells {
    /// `client` が `colormap` の画素 `pixel` を一つ確保する。
    pub(in super::super) fn take(&mut self, colormap: u32, client: Client, pixel: u32) {
        for channel in Channel::ALL {
            let count = self.0.entry((colormap, client, channel, channel.of(pixel))).or_insert(0);
            *count = count.saturating_add(1);
        }
    }

    /// 確保した欄を一つ放す。確保していなければ偽。
    fn give(&mut self, cell: Cell) -> bool {
        let Some(count) = self.0.get_mut(&cell) else { return false };
        *count = count.saturating_sub(1);
        if *count == 0 {
            self.0.remove(&cell);
        }
        true
    }

    fn retain(&mut self, keep: impl Fn(u32, Client) -> bool) {
        self.0.retain(|&(colormap, client, _, _), _| keep(colormap, client));
    }

    pub(super) fn drop_colormap(&mut self, gone: u32) {
        self.retain(|colormap, _| colormap != gone);
    }

    pub(in super::super) fn drop_client(&mut self, gone: Client) {
        self.retain(|_, client| client != gone);
    }

    /// `client` が `from` で確保した欄を `to` へ移す。
    pub(super) fn shift(&mut self, client: Client, [from, to]: [u32; 2]) {
        let mut held = Vec::new();
        for (&cell, &count) in &self.0 {
            if cell.0 == from && cell.1 == client {
                held.push((cell, count));
            }
        }
        for ((colormap, owner, channel, value), count) in held {
            self.0.remove(&(colormap, owner, channel, value));
            self.0.insert((to, owner, channel, value), count);
        }
    }
}

/// `FreeColors` の一つの色の欄を放した結果。
#[derive(Default)]
struct Freed {
    /// 最後の誤り。
    error: Option<Code>,
    /// 色の面の外のビットを持つ最後の画素。
    bad: Option<u32>,
}

impl Cells {
    fn free_channel(&mut self, (colormap, client, channel): (u32, Client, Channel), pixels: &[u32], mask: u32, freed: &mut Freed) {
        if pixels.is_empty() {
            return;
        }
        let mut error = None;
        let mask = mask & channel.mask();
        // `mask` のビットの一部を全部、小さい順に。
        let mut bits = 0_u32;
        loop {
            for &pixel in pixels {
                if pixel & !COLOURS != 0 {
                    freed.bad = Some(pixel | bits);
                    error = Some(Code::Value);
                } else if !self.give((colormap, client, channel, channel.of(pixel | bits))) {
                    error = Some(Code::Access);
                }
            }
            if bits == mask {
                break;
            }
            bits = bits.wrapping_sub(mask) & mask;
        }
        freed.error = error.or(freed.error);
    }
}

impl Server {
    pub(in super::super) fn free_colors(&mut self, client: Client, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let colormap = fields.u32()?;
        let mask = fields.u32()?;
        let mut pixels = Vec::new();
        while fields.remaining() > 0 {
            pixels.push(fields.u32()?);
        }
        self.colormap(colormap)?;
        let mut freed = Freed::default();
        for channel in Channel::ALL {
            self.colormaps.cells.free_channel((colormap, client, channel), &pixels, mask, &mut freed);
        }
        if let Some(&first) = pixels.first()
            && mask & !COLOURS != 0
        {
            return Err(Fail::Error(Code::Value, first | mask));
        }
        match freed.error {
            Some(code) => Err(Fail::Error(code, freed.bad.unwrap_or_default())),
            None => Ok(()),
        }
    }

    /// `StoreColors`。欄は一つ 12 バイト。TrueColor の欄は書けない。
    pub(in super::super) fn store_colors(&self, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let colormap = fields.u32()?;
        self.colormap(colormap)?;
        if !fields.remaining().is_multiple_of(12) {
            return Err(Fail::Error(Code::Length, 0));
        }
        Err(Fail::Error(Code::Access, 0))
    }

    /// `StoreNamedColor`。名前を調べてから、書けないと答える。
    pub(in super::super) fn store_named_color(&self, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let colormap = fields.u32()?;
        fields.skip(4)?;
        let name = super::super::named::counted(fields)?;
        self.colormap(colormap)?;
        super::super::named::pixel(name).ok_or(Fail::Error(Code::Name, 0))?;
        Err(Fail::Error(Code::Access, 0))
    }

    /// `AllocColorCells` と `AllocColorPlanes`。TrueColor の欄は確保できないので、欄を確かめて `Alloc` の誤り。
    /// `extra` は数の欄の後ろにある欄の数。
    pub(in super::super) fn alloc_cells(&self, contiguous: u8, extra: usize, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let colormap = fields.u32()?;
        let colors = fields.u16()?;
        fields.skip(extra)?;
        fields.done()?;
        self.colormap(colormap)?;
        if colors == 0 {
            return Err(Fail::Error(Code::Value, 0));
        }
        if contiguous > 1 {
            return Err(Fail::Error(Code::Value, u32::from(contiguous)));
        }
        Err(Fail::Error(Code::Alloc, colormap))
    }
}
