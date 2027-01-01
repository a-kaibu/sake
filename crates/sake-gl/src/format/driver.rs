//! ドライバー (Windows の互換パック) が挙げる形式。並びは guest/gl2formats.golden で測った。
//!
//! 番号は、標本の数 (4 通り)、色 (4 通り)、奥行きとステンシル (3 通り)、フラグ (6 通り)、累積の有無の順の入れ子。

use super::*;

/// ドライバーの形式の数。
pub(super) const COUNT: u32 = 576;

/// フラグの 6 通り。奇数番目が二枚の面。
const FLAGS: [u16; 6] = [0x8024, 0x8225, 0x8034, 0x8235, 0x8425, 0x8435];

/// 一つの色の並び。
#[derive(Clone, Copy)]
enum Pigment {
    /// 8 ビットずつの赤・緑・青。
    Opaque,
    /// 8 ビットずつの赤・緑・青・アルファ。
    Alpha,
    /// 16 ビットずつ。
    Wide,
    /// 10・10・10・2 ビット。
    Deep,
}

/// 番号の分けた中身。
#[derive(Clone, Copy)]
pub(super) struct Entry {
    /// 標本の数の段 (0 が一つ)。
    sample: u32,
    pigment: Pigment,
    /// 0 が 24 ビットの奥行き、1 が 16 ビット、2 が 24 ビットの奥行きと 8 ビットのステンシル。
    plane: u32,
    flag: u32,
    accum: bool,
}

impl Entry {
    /// ドライバーの番号 `number` の中身。後ろに続く GDI Generic の番号は `None`。
    pub(super) const fn new(number: u32) -> Option<Entry> {
        let Some(at) = number.checked_sub(1) else { return None };
        if at >= COUNT {
            return None;
        }
        let pigment = match (at / 36) % 4 {
            0 => Pigment::Opaque,
            1 => Pigment::Alpha,
            2 => Pigment::Wide,
            _ => Pigment::Deep,
        };
        Some(Entry { sample: at / 144, pigment, plane: (at / 12) % 3, flag: (at / 2) % 6, accum: at % 2 == 1 })
    }

    pub(super) const fn drawable(self) -> bool {
        self.sample == 0 && matches!(self.pigment, Pigment::Opaque | Pigment::Alpha)
    }

    const fn flags(self) -> u16 {
        let [single, double, single_gdi, double_gdi, copied, copied_gdi] = FLAGS;
        match self.flag {
            0 => single,
            1 => double,
            2 => single_gdi,
            3 => double_gdi,
            4 => copied,
            _ => copied_gdi,
        }
    }

    const fn depth(self) -> Depth {
        if self.plane == 1 { Depth::Unorm16 } else { Depth::Unorm24 }
    }

    pub(super) const fn format(self) -> Format {
        let kind = match self.pigment {
            Pigment::Opaque => Kind::Rgb,
            Pigment::Alpha | Pigment::Wide | Pigment::Deep => Kind::Rgba,
        };
        let buffers = if self.flags() & 1 == 0 { Buffers::Single } else { Buffers::Double };
        Format { color: Color::Bits32, kind, buffers, depth: self.depth(), origin: Origin::Driver { stencil: self.plane == 2, accum: self.accum } }
    }

    pub(super) const fn descriptor(self) -> [u8; DESCRIPTOR_LEN] {
        let [f0, f1] = self.flags().to_le_bytes();
        let (color, [red, red_at, green, green_at, blue, blue_at, alpha, alpha_at]) = match self.pigment {
            Pigment::Opaque => (24, [8, 16, 8, 8, 8, 0, 0, 0]),
            Pigment::Alpha => (32, [8, 16, 8, 8, 8, 0, 8, 24]),
            Pigment::Wide => (64, [16, 0, 16, 16, 16, 32, 16, 48]),
            Pigment::Deep => (32, [10, 0, 10, 10, 10, 20, 2, 30]),
        };
        let (accum, part) = if self.accum { (64, 16) } else { (0, 0) };
        let stencil = if self.plane == 2 { STENCIL_BITS } else { 0 };
        [
            40, 0, 1, 0, f0, f1, 0, 0, // 大きさ、版、フラグ
            0, color, red, red_at, green, green_at, blue, blue_at, // 型と色
            alpha, alpha_at, accum, part, part, part, part, // アルファと累積
            self.depth().bits(), stencil, 0, 0, 0, // 奥行き、ステンシル、補助、重ね、予約
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, // 三つのマスク
        ]
    }
}
