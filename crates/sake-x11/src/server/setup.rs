//! 接続の始め。認証は求めない (ソケットに届くのは同じ機械の中のゲストだけ)。

use sake_geom::Size;
use sake_num::Clamped as _;

use super::{COLORMAP, Client, RESOURCE_MASK, RESOURCE_SHIFT, ROOT, VISUAL};
use sake_num::Endian;

use crate::wire::{Writer, pad};

/// 接続の始めの読み取り。
pub(super) enum Greeting {
    /// まだ足りない。
    Partial,
    /// バイトの順の印か版が読めない。
    Unreadable,
    /// 読めた。`length` は接続の始めの長さ。
    Read { order: Endian, length: usize },
}

pub(super) fn read(bytes: &[u8]) -> Greeting {
    let Some(&[order, _, a, b, _, _, c, d, e, f, _, _]) = bytes.first_chunk::<12>() else { return Greeting::Partial };
    let order = match order {
        b'l' => Endian::Little,
        b'B' => Endian::Big,
        _ => return Greeting::Unreadable,
    };
    if order.u16([a, b]) != 11 {
        return Greeting::Unreadable;
    }
    let name = usize::from(order.u16([c, d]));
    let secret = usize::from(order.u16([e, f]));
    let length = [name, pad(name), secret, pad(secret)].into_iter().fold(12_usize, usize::saturating_add);
    if bytes.len() < length { Greeting::Partial } else { Greeting::Read { order, length } }
}

/// 1 インチに 96 画素の画面の、画素の長さのミリメートル。
fn millimetres(pixels: u16) -> u16 {
    let millimetres = u32::from(pixels).saturating_mul(254) / 960;
    u16::clamped(millimetres)
}

/// 接続を受ける返事。画面は一つで、深さ 24 の TrueColor。
pub(super) fn accept(order: Endian, client: Client, screen: Size<u16>) -> Vec<u8> {
    let vendor = b"sake";
    let formats: [(u8, u8); 2] = [(1, 1), (24, 32)];
    let mut body = Writer::new(order)
        .u32(12_101_009)
        .u32(client.0 << RESOURCE_SHIFT)
        .u32(RESOURCE_MASK)
        .u32(256)
        .u16(4)
        .u16(u16::MAX)
        .u8(1)
        .u8(2)
        .u8(0)
        .u8(0)
        .u8(32)
        .u8(32)
        .u8(8)
        .u8(255)
        .zeros(4)
        .padded(vendor);
    for (depth, bits) in formats {
        body = body.u8(depth).u8(bits).u8(32).zeros(5);
    }
    body = body
        .u32(ROOT.0)
        .u32(COLORMAP)
        .u32(0x00FF_FFFF)
        .u32(0)
        .u32(0)
        .u16(screen.width)
        .u16(screen.height)
        .u16(millimetres(screen.width))
        .u16(millimetres(screen.height))
        .u16(1)
        .u16(1)
        .u32(VISUAL)
        .u8(0)
        .u8(0)
        .u8(24)
        .u8(2)
        // 深さ 24、見た目は一つ。
        .u8(24)
        .u8(0)
        .u16(1)
        .zeros(4)
        .u32(VISUAL)
        .u8(4)
        .u8(8)
        .u16(256)
        .u32(0x00FF_0000)
        .u32(0x0000_FF00)
        .u32(0x0000_00FF)
        .zeros(4)
        // 深さ 1、見た目は無い。
        .u8(1)
        .u8(0)
        .u16(0)
        .zeros(4);
    let words = u16::clamped(body.len() / 4);
    Writer::new(order).u8(1).u8(0).u16(11).u16(0).u16(words).raw(&body.finish()).finish()
}
