//! 命令の解読: バイト列から [`Inst`] を作る。メモリも CPU の状態も読まない。

use crate::inst::{AddrSize, Inst, MemRef, Rep, Seg};
use crate::state::{Reg, RegBits, Width};

pub mod mmx;
mod one_byte;
pub mod segmented;
pub mod sse;
mod two_byte;
pub mod x87;


/// 一つの命令の最大のバイト数。
pub const MAX_LEN: u8 = 15;

/// 解読できなかった理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecodeError {
    /// 渡したバイト列が命令の途中で終わっている。続きを足して解読し直す。
    Short,
    /// 命令は存在するが、この実行器が扱わない。ゲストの誤りではなく、ランタイムの対応範囲である。
    Unsupported,
    /// 命令として定義されていない (#UD)。
    Invalid,
    /// 15 バイトを超える (#GP)。
    TooLong,
}

/// ModRM (と SIB、変位) を読む。reg の欄の 3 ビットと、r/m の側を返す。番地の幅が 16 ビット (0x67) なら
/// 16 ビットの形 ([`modrm16`]) で読む。
#[flux_rs::spec(fn(cur: &mut Cursor[@len, @at], prefixes: &Prefixes) -> Result<(RegBits, Rm), DecodeError>[#ok]
    ensures cur: Cursor[len, #out], at <= out, ok => at < out)]
fn modrm(cur: &mut Cursor<'_>, prefixes: &Prefixes) -> Result<(RegBits, Rm), DecodeError> {
    let seg = prefixes.seg;
    let byte = cur.u8()?;
    let (mode, reg, rm) = ((byte / 64) % 4, (byte / 8) % 8, byte % 8);
    if mode == 3 {
        return Ok((reg, Rm::Reg(rm)));
    }
    if prefixes.addr == AddrSize::A16 {
        return Ok((reg, Rm::Mem(modrm16(cur, seg, mode, rm)?)));
    }
    let (base, index) = if rm == 4 {
        let sib = cur.u8()?;
        let (scale, index, base) = ((sib / 64) % 4, (sib / 8) % 8, sib % 8);
        let index = if index == 4 { None } else { Some((Reg::from_bits(index), scale)) };
        let base = if base == 5 && mode == 0 { None } else { Some(Reg::from_bits(base)) };
        (base, index)
    } else if rm == 5 && mode == 0 {
        (None, None)
    } else {
        (Some(Reg::from_bits(rm)), None)
    };
    let disp = match mode {
        0 if base.is_none() => cur.u32()?,
        0 => 0,
        1 => cur.i8()?,
        _ => cur.u32()?,
    };
    cur.stack_based = on_the_stack(base);
    Ok((reg, Rm::Mem(MemRef { seg, base, index, disp, addr: AddrSize::A32 })))
}

/// 命令の前に付いた接頭辞。
#[flux_rs::refined_by(narrow: bool)]
struct Prefixes {
    /// オペランドの幅が 16 ビット。
    #[flux_rs::field(bool[narrow])]
    narrow: bool,
    /// 0x66 がある。SSE の命令を選ぶ欄を兼ねる (既定が 16 ビットのコードでは `narrow` と逆になる)。
    size_prefix: bool,
    lock: bool,
    rep: Rep,
    seg: Seg,
    /// 番地の幅 (0x67 で 16 ビット)。
    addr: AddrSize,
}

impl Prefixes {
    /// 8 ビットでない方の幅。
    #[flux_rs::spec(fn(self: &Self[@narrow]) -> Width[if narrow { Width::W16 } else { Width::W32 }])]
    const fn wide(&self) -> Width {
        if self.narrow { Width::W16 } else { Width::W32 }
    }

    /// 最下位ビットが 0 なら 8 ビット、1 なら [`Prefixes::wide`] の命令の幅。
    #[flux_rs::spec(fn(self: &Self[@narrow], opcode: u8[@op]) -> Width[
        if op % 2 == 0 { Width::W8 } else if narrow { Width::W16 } else { Width::W32 }
    ])]
    const fn width(&self, opcode: u8) -> Width {
        match opcode % 2 { 0 => Width::W8, _ => self.wide() }
    }

    /// スタックや EIP を 16 ビットで扱う形は、この実行器の対応範囲に無い。
    #[flux_rs::spec(fn(self: &Self[@narrow]) -> Result<(), DecodeError>[!narrow])]
    const fn only_wide(&self) -> Result<(), DecodeError> {
        if self.narrow { Err(DecodeError::Unsupported) } else { Ok(()) }
    }
}

/// `eip` に置かれた命令を解読する。`bytes` は命令の先頭から始まるバイト列で、
/// 命令より長くてよい。
///
/// # 契約
/// - 拒む: バイト列が命令の途中で終われば `Short`、扱わない命令は `Unsupported`、定義されていない命令 (LOCK を付けられない命令を含む) は `Invalid`、15 バイトを超えれば `TooLong`
/// - 後: `eip` に置かれた先頭の命令の長さ・意味・不可分か・セグメントを替える接頭辞。分岐先は命令の終わりからの相対を足した番地 @test(sake-cpu::iced any_bytes_agree_with_iced) @test(sake-cpu::iced every_two_byte_opcode_and_modrm_agrees_with_iced) @test(any_bytes_decode_without_panicking)
#[flux_rs::spec(fn(bytes: &[u8][@len], eip: u32) -> Result<Inst, DecodeError>{ok: len != 0 || !ok})]
pub fn decode(bytes: &[u8], eip: u32) -> Result<Inst, DecodeError> {
    let mut cur = Cursor::new(bytes);
    let (prefixes, opcode) = read_prefixes(&mut cur)?;
    finish(cur, &prefixes, opcode, eip)
}

/// 接頭辞を読み、その後の最初の (接頭辞でない) バイトを返す。
///
/// # 契約
/// - 拒む: 接頭辞の後を読めなければ `u8` と同じ誤り
/// - 後: 接頭辞 (後に書いたものが勝つ) と、最初の接頭辞でないバイトを返し、そこまで読み進める @kani(decode_prefixes_never_panic)
/// - 失敗: 変えうる cur.at — 読めた分だけ進む。誤りのとき解読は位置を使わずに捨てる
#[flux_rs::spec(fn(cur: &mut Cursor[@len, @at]) -> Result<(Prefixes, u8), DecodeError>[#ok]
    ensures cur: Cursor[len, #out], at <= out, ok => at < out)]
fn read_prefixes(cur: &mut Cursor<'_>) -> Result<(Prefixes, u8), DecodeError> {
    let mut prefixes = Prefixes { narrow: false, size_prefix: false, lock: false, rep: Rep::None, seg: Seg::Flat, addr: AddrSize::A32 };
    let opcode = loop {
        let byte = cur.u8()?;
        match byte {
            0x66 => {
                prefixes.narrow = true;
                prefixes.size_prefix = true;
            }
            0x67 => prefixes.addr = AddrSize::A16,
            0xF0 => prefixes.lock = true,
            0xF2 => prefixes.rep = Rep::Repne,
            0xF3 => prefixes.rep = Rep::Rep,
            0x26 | 0x2E | 0x36 | 0x3E => prefixes.seg = Seg::Flat,
            0x64 => prefixes.seg = Seg::Fs,
            0x65 => prefixes.seg = Seg::Gs,
            other => break other,
        }
    };
    Ok((prefixes, opcode))
}

/// Kani の証明が接頭辞の読み取りを確かめるための入口 (src/proofs.rs)。
#[cfg(kani)]
pub(crate) mod parts {
    use super::{Cursor, DecodeError, read_prefixes};

    /// 接頭辞を読んだ後の位置と、最初の接頭辞でないバイト。
    pub(crate) fn prefixes(bytes: &[u8]) -> Result<(u8, u8), DecodeError> {
        let mut cur = Cursor::new(bytes);
        let (_, opcode) = read_prefixes(&mut cur)?;
        Ok((cur.at, opcode))
    }
}

/// 位置 `offset` を幅 `width` で回したもの。
const fn wrapped(width: Width, offset: u32) -> u32 {
    offset & width.mask()
}

#[cfg(test)]
mod tests;

mod modrm;
use self::modrm::{on_the_stack, modrm16};
pub use self::modrm::{Rm};
mod lock;
use self::lock::atomicity;

mod cursor;
use self::cursor::{finish, short_target, near_target};
pub use self::cursor::{Cursor};
