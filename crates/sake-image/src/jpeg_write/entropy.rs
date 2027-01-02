//! 量子化した係数をハフマン符号にして書く。

use sake_num::Clamped;
use sake_save::Save;

use super::dct::Block;
use super::custom::Custom;
use super::tables::{Class, Huffman, Quantizer, ZIGZAG};

/// 値ごとの符号とその長さ。
struct Codes([(u16, u32); 256]);

impl Codes {
    /// 附属書 C の順に符号を振る。libjpeg が受けない表 (符号がある長さで全て 1 の符号まで使う、同じ値が二度出る、直流の値が
    /// 15 を超える) と、値の無い表は `None`。
    fn new(table: Huffman<'_>, class: Class) -> Option<Codes> {
        if table.values.is_empty() || class == Class::Dc && table.values.iter().any(|&value| value > 15) {
            return None;
        }
        let mut codes = [(0, 0); 256];
        let mut values = table.values.iter();
        let mut code = 0_u32;
        for (length, &count) in (1_u32..).zip(&table.counts) {
            if values.len() == 0 {
                break;
            }
            for &value in values.by_ref().take(usize::from(count)) {
                let slot = codes.get_mut(usize::from(value))?;
                if slot.1 != 0 {
                    return None;
                }
                *slot = (u16::clamped(code), length);
                code = code.saturating_add(1);
            }
            if code >= 1_u32 << (length & 31) {
                return None;
            }
            code <<= 1;
        }
        Some(Codes(codes))
    }
}

/// 成分が使うハフマン表の符号。
pub(super) struct Tables {
    dc: [Codes; 2],
    ac: [Codes; 2],
}

impl Tables {
    /// `custom` の表の符号。`colored` でなければ色差の表は使わないので、調べずに明るさの表を置く。受けない表があれば `None`。
    pub fn new(custom: &Custom, colored: bool) -> Option<Tables> {
        let second = if colored { Quantizer::Chroma } else { Quantizer::Luma };
        let made = |class, quantizer| Codes::new(custom.huffman(class, quantizer), class);
        Some(Tables {
            dc: [made(Class::Dc, Quantizer::Luma)?, made(Class::Dc, second)?],
            ac: [made(Class::Ac, Quantizer::Luma)?, made(Class::Ac, second)?],
        })
    }

    const fn of(&self, class: Class, quantizer: Quantizer) -> &Codes {
        let [luma, chroma] = match class {
            Class::Dc => &self.dc,
            Class::Ac => &self.ac,
        };
        match quantizer {
            Quantizer::Luma => luma,
            Quantizer::Chroma => chroma,
        }
    }
}

/// 書きかけのビットと、成分ごとの直前の直流。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) struct Entropy {
    /// まだバイトにならない下位の `held` ビット。
    bits: u32,
    held: u32,
    previous: Vec<i16>,
}

impl Entropy {
    pub fn new(components: usize) -> Entropy {
        Entropy { bits: 0, held: 0, previous: vec![0; components] }
    }

    /// 下位の `length` ビット (24 まで) を足し、揃ったバイトを書く。0xff の後には 0 を置く。
    fn put(&mut self, out: &mut Vec<u8>, value: u32, length: u32) {
        // 長さは 24 まで。
        let mask = (1_u32 << (length & 31)).wrapping_sub(1);
        self.bits = (self.bits << (length & 31)) | (value & mask);
        self.held = self.held.saturating_add(length);
        while self.held >= 8 {
            self.held = self.held.saturating_sub(8);
            let [byte, ..] = (self.bits >> (self.held & 31)).to_le_bytes();
            out.push(byte);
            if byte == 0xff {
                out.push(0);
            }
        }
    }

    /// 値 `symbol` の符号を書く。表に符号の無い値は、libjpeg-turbo と同じに何も書かない。
    fn code(&mut self, out: &mut Vec<u8>, table: &Codes, symbol: u8) {
        if let Some(&(code, length)) = table.0.get(usize::from(symbol)) {
            self.put(out, u32::from(code), length);
        }
    }

    /// 大きさの区分の符号 (上位の 4 ビットは前の 0 の数) と、値の下位ビット。
    fn value(&mut self, out: &mut Vec<u8>, table: &Codes, zeros: u8, value: i16) {
        let size = 16_u32.saturating_sub(value.unsigned_abs().leading_zeros());
        let [low, ..] = size.to_le_bytes();
        self.code(out, table, (zeros << 4) | low);
        let extra = if value < 0 { i32::from(value).wrapping_sub(1) } else { i32::from(value) };
        self.put(out, extra.cast_unsigned(), size);
    }

    /// 成分 `component` の一つのブロック。
    pub fn block(&mut self, out: &mut Vec<u8>, tables: &Tables, (component, quantizer): (usize, Quantizer), block: Block) {
        let [dc, ..] = block;
        let Some(previous) = self.previous.get_mut(component) else { return };
        let difference = dc.saturating_sub(*previous);
        *previous = dc;
        self.value(out, tables.of(Class::Dc, quantizer), 0, difference);
        let ac = tables.of(Class::Ac, quantizer);
        let mut zeros = 0_u8;
        for at in ZIGZAG.into_iter().skip(1) {
            let Some(&value) = block.get(usize::from(at)) else { continue };
            if value == 0 {
                zeros = zeros.saturating_add(1);
                continue;
            }
            while zeros > 15 {
                self.code(out, ac, 0xf0);
                zeros = zeros.saturating_sub(16);
            }
            self.value(out, ac, zeros, value);
            zeros = 0;
        }
        if zeros > 0 {
            self.code(out, ac, 0);
        }
    }

    /// 残りのビットを 1 で埋めて書く。
    pub fn finish(&mut self, out: &mut Vec<u8>) {
        if self.held > 0 {
            let rest = 8_u32.saturating_sub(self.held);
            self.put(out, u32::MAX, rest);
        }
    }
}
