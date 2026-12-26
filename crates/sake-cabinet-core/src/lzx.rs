//! LZX のまとまりの展開 (CFFOLDER の typeCompress が 3)。
//!
//! CFDATA の一つは 32768 バイト (まとまりの終わりは短い) の枠一つを持ち、ビットの流れは枠ごとに 16 ビットの境目から始まる。
//! ブロックは枠をまたぐので、窓・直前の三つの距離・符号の長さ・残りの長さを [`Lzx`] が持ち越す。状態は番号の付いた欄なので、
//! 呼び出しの途中で保存できる。流れの形は Windows の makecab で詰めた書庫 (tests/data) で確かめた。

use sake_num::{Absent, OrAbsent};
use sake_save::Save;

mod bits;
mod huffman;

use bits::Bits;
use huffman::Code;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 一つの枠の展開後の大きさの上限。
pub const FRAME: usize = 0x8000;
/// 文字の数。
const CHARS: usize = 256;
/// 長さの木の記号の数。
const LENGTHS: usize = 249;
/// 一致の最も短い長さ。
const SHORTEST: usize = 2;
/// 見出しの長さの欄がこの値なら、長さの木の記号を足す。
const LONG: usize = 7;
/// E8 の訳を行う枠の数の上限。
const TRANSLATED_FRAMES: u32 = 32768;

/// いま読んでいるブロックの種類と、その符号。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
enum Kind {
    /// ブロックの見出しを読む前。
    #[save(1)]
    Between,
    /// 逐語のブロック。
    #[save(2)]
    Verbatim,
    /// 整列のブロック。
    #[save(3)]
    Aligned {
        /// 整列の木の符号の長さ。
        #[save(1)]
        lengths: [u8; 8],
    },
    /// 無圧縮のブロック。
    #[save(4)]
    Uncompressed {
        /// 終わりに詰めのバイトが一つある (ブロックの長さが奇数)。
        #[save(1)]
        padded: bool,
    },
}

/// LZX の展開の状態。まとまりの初めに作り、枠を順に [`Lzx::frame`] に渡す。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Lzx {
    /// 窓。大きさは 2 の累乗。
    #[save(1)]
    window: Vec<u8>,
    /// これまでに展開したバイトの数 (窓の次に書く位置は、この数を窓の大きさで割った余り)。
    #[save(2)]
    made: u64,
    /// 直前の三つの距離。
    #[save(3)]
    recent: [u32; 3],
    /// 主の木の符号の長さ (次のブロックは差を読む)。
    #[save(4)]
    main: Vec<u8>,
    /// 長さの木の符号の長さ。
    #[save(5)]
    lengths: Vec<u8>,
    /// ブロックの種類。
    #[save(6)]
    kind: Kind,
    /// ブロックの残りの展開後の大きさ。
    #[save(7)]
    remaining: u32,
    /// E8 の訳のファイルの大きさ (0 なら訳さない)。流れの初めに読むまで `None`。
    #[save(8)]
    translation: Option<u32>,
    /// 展開した枠の数。
    #[save(9)]
    frames: u32,
    /// 詰めのバイトが次の枠の初めにある。
    #[save(10)]
    pad: bool,
}

/// 窓の大きさ 2^`bits` の位置の区分の数。
///
/// # 契約
/// - 拒む: 15 から 21 の外は `None`
/// - 後: 位置の区分の数 @test(sake_cabinet_core lzx::tests::the_slots_cover_the_window)
///
/// 篩型で絞らない: 大きさは書庫の値で、どの値もある
#[must_use]
pub const fn slots(bits: u32) -> Option<u32> {
    match bits {
        15..=19 => Some(bits.saturating_mul(2)),
        20 => Some(42),
        21 => Some(50),
        _ => None,
    }
}

/// 位置の区分 `slot` の、続けて読むビットの数。
const fn footer(slot: u32) -> u32 {
    match slot {
        0..4 => 0,
        4..36 => (slot / 2).saturating_sub(1),
        _ => 17,
    }
}

/// 位置の区分 `slot` の初めの値 (前の区分の幅の和)。
fn base(slot: u32) -> u32 {
    (0..slot).map(|before| 1_u32.wrapping_shl(footer(before))).fold(0, u32::saturating_add)
}

impl Lzx {
    /// 窓の大きさ 2^`bits` の、まとまりの初めの状態。
    ///
    /// # 契約
    /// - 拒む: 15 から 21 の外の大きさは `None`
    /// - 後: 何も展開していない状態 @test(sake_cabinet_core lzx::tests::the_slots_cover_the_window)
    ///
    /// 篩型で絞らない: 大きさは書庫の値で、どの値もある
    #[must_use]
    pub fn new(bits: u32) -> Option<Self> {
        let main = usize::try_from(slots(bits)?).ok()?.checked_mul(8)?.checked_add(CHARS)?;
        Some(Self {
            window: vec![0; 1 << bits],
            made: 0,
            recent: [1, 1, 1],
            main: vec![0; main],
            lengths: vec![0; LENGTHS],
            kind: Kind::Between,
            remaining: 0,
            translation: None,
            frames: 0,
            pad: false,
        })
    }

    /// 一つの CFDATA の中身 `data` を、ちょうど `size` バイトに展開する。
    ///
    /// # 契約
    /// - 拒む: 壊れた流れと [`FRAME`] を超える大きさは `None`。拒んだ後の状態は使えない
    /// - 後: 展開した `size` バイト (E8 の呼び出しの宛先を訳したもの) @test(sake_cabinet_core lzx::tests::makecab_folders_expand) @test(sake_cabinet_core lzx::tests::a_written_stream_expands_to_what_it_says) @test(sake_cabinet_core lzx::tests::any_bytes_are_answered)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 中身と大きさは書庫の値で、どの値もある
    pub fn frame(&mut self, data: &[u8], size: usize) -> Option<Vec<u8>> {
        if size > FRAME {
            return None;
        }
        let mut data = data;
        if self.pad {
            data = data.get(1..)?;
            self.pad = false;
        }
        let mut bits = Bits::new(data);
        if self.translation.is_none() {
            self.translation = Some(if bits.take(1)? == 1 { bits.long()? } else { 0 });
        }
        let mut plain = Vec::with_capacity(size);
        while plain.len() < size {
            if self.remaining == 0 {
                self.block(&mut bits)?;
            }
            let room = u32::try_from(size.checked_sub(plain.len())?).ok()?;
            let run = room.min(self.remaining);
            let before = plain.len();
            match self.kind {
                Kind::Between => return None,
                Kind::Uncompressed { padded } => {
                    for &byte in bits.raw(usize::try_from(run).ok()?)? {
                        self.put(&mut plain, byte)?;
                    }
                    if padded && run == self.remaining {
                        self.pad = bits.skip_pad();
                    }
                }
                Kind::Verbatim => self.matches(&mut bits, None, &mut plain, run)?,
                Kind::Aligned { lengths } => {
                    let aligned = Code::new(&lengths)?;
                    self.matches(&mut bits, Some(&aligned), &mut plain, run)?;
                }
            }
            // 一致は枠とブロックの終わりを越えない。
            if plain.len().checked_sub(before)? != usize::try_from(run).ok()? {
                return None;
            }
            self.remaining = self.remaining.checked_sub(run)?;
        }
        self.translate(&mut plain)?;
        self.frames = self.frames.saturating_add(1);
        Some(plain)
    }

    /// 次のブロックの見出しと符号を読む。
    fn block(&mut self, bits: &mut Bits<'_>) -> Option<()> {
        let kind = bits.take(3)?;
        let high = bits.take(16)?;
        self.remaining = (high << 8) | bits.take(8)?;
        if self.remaining == 0 {
            return None;
        }
        self.kind = match kind {
            1 => {
                self.codes(bits)?;
                Kind::Verbatim
            }
            2 => {
                let mut lengths = [0; 8];
                for length in &mut lengths {
                    *length = u8::try_from(bits.take(3)?).ok()?;
                }
                self.codes(bits)?;
                Kind::Aligned { lengths }
            }
            3 => {
                bits.align()?;
                for distance in &mut self.recent {
                    let &[a, b, c, d] = bits.raw(4)? else { return None };
                    *distance = u32::from_le_bytes([a, b, c, d]);
                }
                Kind::Uncompressed { padded: self.remaining % 2 == 1 }
            }
            _ => return None,
        };
        Some(())
    }

    /// 主の木 (文字と一致の見出し) と長さの木の符号の長さを読む。
    fn codes(&mut self, bits: &mut Bits<'_>) -> Option<()> {
        let (chars, headers) = self.main.split_at_mut_checked(CHARS)?;
        huffman::read_lengths(bits, chars)?;
        huffman::read_lengths(bits, headers)?;
        huffman::read_lengths(bits, &mut self.lengths)
    }

    /// 符号で表した文字と一致を、`run` バイトになるまで展開する。
    fn matches(&mut self, bits: &mut Bits<'_>, aligned: Option<&Code>, plain: &mut Vec<u8>, run: u32) -> Option<()> {
        let main = Code::new(&self.main)?;
        let lengths = Code::new(&self.lengths)?;
        let end = plain.len().checked_add(usize::try_from(run).ok()?)?;
        while plain.len() < end {
            let symbol = usize::from(main.decode(bits)?);
            let Some(header) = symbol.checked_sub(CHARS) else {
                self.put(plain, u8::try_from(symbol).ok()?)?;
                continue;
            };
            let mut length = header % 8;
            if length == LONG {
                length = length.checked_add(usize::from(lengths.decode(bits)?))?;
            }
            let distance = self.distance(bits, aligned, u32::try_from(header / 8).ok()?)?;
            let size = u64::try_from(self.window.len()).ok()?;
            if distance == 0 || u64::from(distance) > size {
                return None;
            }
            for _ in 0..length.checked_add(SHORTEST)? {
                let from = self.made.wrapping_add(size).wrapping_sub(u64::from(distance)).checked_rem(size)?;
                let byte = *self.window.get(usize::try_from(from).ok()?)?;
                self.put(plain, byte)?;
            }
        }
        Some(())
    }

    /// 位置の区分 `slot` の一致の距離を読み、直前の三つの距離を進める。
    fn distance(&mut self, bits: &mut Bits<'_>, aligned: Option<&Code>, slot: u32) -> Option<u32> {
        let [first, second, third] = self.recent;
        let (distance, recent) = match slot {
            0 => (first, [first, second, third]),
            1 => (second, [second, first, third]),
            2 => (third, [third, second, first]),
            _ => {
                let width = footer(slot);
                let extra = match aligned {
                    Some(aligned) if width >= 3 => (bits.take(width.checked_sub(3)?)? << 3).checked_add(u32::from(aligned.decode(bits)?))?,
                    _ => bits.take(width)?,
                };
                let distance = base(slot).checked_add(extra)?.checked_sub(2)?;
                (distance, [distance, first, second])
            }
        };
        self.recent = recent;
        Some(distance)
    }

    /// 一バイトを窓と出力に足す。
    fn put(&mut self, plain: &mut Vec<u8>, byte: u8) -> Option<()> {
        let size = u64::try_from(self.window.len()).ok()?;
        let at = usize::try_from(self.made.checked_rem(size)?).ok()?;
        *self.window.get_mut(at)? = byte;
        self.made = self.made.wrapping_add(1);
        plain.push(byte);
        Some(())
    }

    /// E8 の呼び出しの絶対の宛先を、相対の宛先に戻す。窓は訳す前のまま持つ。
    fn translate(&self, plain: &mut [u8]) -> Option<()> {
        let file = self.translation.map(u32::cast_signed).absent(Absent::Unset, 0);
        let Some(last) = plain.len().checked_sub(10).filter(|_| file != 0 && self.frames < TRANSLATED_FRAMES) else {
            return Some(());
        };
        // この枠の初めの、まとまりの中の位置。
        let start = i32::try_from(self.made.checked_sub(u64::try_from(plain.len()).ok()?)?).ok()?;
        let mut at = 0_usize;
        while at < last {
            if plain.get(at) != Some(&0xE8) {
                at = at.checked_add(1)?;
                continue;
            }
            let here = start.checked_add(i32::try_from(at).ok()?)?;
            let target = plain.get_mut(at.checked_add(1)?..at.checked_add(5)?)?.first_chunk_mut::<4>()?;
            let absolute = i32::from_le_bytes(*target);
            if absolute >= here.checked_neg()? && absolute < file {
                let relative = if absolute >= 0 { absolute.wrapping_sub(here) } else { absolute.wrapping_add(file) };
                *target = relative.to_le_bytes();
            }
            at = at.checked_add(5)?;
        }
        Some(())
    }
}
