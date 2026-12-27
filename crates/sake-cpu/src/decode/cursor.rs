//! 命令のバイト列を前から読む位置。

use crate::inst::Inst;
use crate::state::Width;
use super::one_byte::one_byte;
use super::two_byte::two_byte;
use super::lock::atomicity;
use super::{DecodeError, MAX_LEN, Prefixes, wrapped};

flux_rs::defs! {
    // 位置 `at` から `n` バイトを読み終えられるか (15 バイトの上限を含む)。
    fn can_read(at: int, len: int, n: int) -> bool { at + n <= len && at + n <= 15 }

    // 位置 `at` から `n` バイトを読もうとして、読めた所まで進んだ位置 (n は 4 まで)。
    fn read_pos(at: int, len: int, n: int) -> int {
        if can_read(at, len, n) { at + n }
        else if can_read(at, len, n - 1) { at + n - 1 }
        else if can_read(at, len, n - 2) { at + n - 2 }
        else if can_read(at, len, n - 3) { at + n - 3 }
        else { at }
    }

    // 負でない `v` を 32 ビットで一回だけ回した値 (v < 2^33 で確かめる場所に限る)。
    fn wrap32(v: int) -> int { if v > 4294967295 { v - 4294967296 } else { v } }
}

/// 命令のバイト列を先頭から読む (15 バイトの上限は 64 ビットの命令も同じで、sake-x64 の解読器も使う)。
#[flux_rs::refined_by(len: int, at: int)]
#[flux_rs::invariant(at <= len && at <= 15)]
#[derive(Clone, Copy)]
pub struct Cursor<'a> {
    #[flux_rs::field(&[u8][len])]
    pub(super) bytes: &'a [u8],
    #[flux_rs::field(u8[at])]
    pub(super) at: u8,
    /// 最後に読んだ ModRM のメモリの基底が BP か SP だった (既定のセグメントが SS になる。平らな番地では使わない)。
    pub(super) stack_based: bool,
}

impl<'a> Cursor<'a> {
    /// `bytes` の先頭から読む。
    ///
    /// # 契約
    /// - 後: 先頭にいる位置 @flux @test(sake-cpu::iced any_bytes_agree_with_iced)
    #[must_use]
    #[flux_rs::spec(fn(bytes: &[u8][@len]) -> Cursor[len, 0])]
    pub const fn new(bytes: &'a [u8]) -> Cursor<'a> {
        Cursor { bytes, at: 0, stack_based: false }
    }
}

impl Cursor<'_> {
    /// # 契約
    /// - 後: 読んだバイトの数 @flux @test(sake-cpu::iced any_bytes_agree_with_iced)
    #[must_use]
    #[flux_rs::spec(fn(self: &Cursor[@len, @at]) -> u8[at])]
    pub const fn at(&self) -> u8 {
        self.at
    }

    /// 次のバイトを、読み進めずに見る。
    ///
    /// # 契約
    /// - 拒む: 15 バイトを読み終えていれば `TooLong`、バイト列が尽きていれば `Short`
    /// - 後: 次のバイト (読み進めない) @test(sake-cpu::iced any_bytes_agree_with_iced)
    #[flux_rs::spec(fn(self: &Cursor[@len, @at]) -> Result<u8, DecodeError>[can_read(at, len, 1)])]
    pub fn peek(&self) -> Result<u8, DecodeError> {
        if self.at >= MAX_LEN {
            return Err(DecodeError::TooLong);
        }
        match self.bytes.get(crate::u8_to_usize(self.at)) {
            Some(byte) => Ok(*byte),
            None => Err(DecodeError::Short),
        }
    }

    /// # 契約
    /// - 拒む: 15 バイトを読み終えていれば `TooLong`、バイト列が尽きていれば `Short`
    /// - 後: 次のバイトを返し、一つ読み進める @test(sake-cpu::iced any_bytes_agree_with_iced)
    /// - 失敗: 何も変えない @test(sake-cpu::iced any_bytes_agree_with_iced)
    #[flux_rs::spec(fn(self: &mut Cursor[@len, @at]) -> Result<u8, DecodeError>[can_read(at, len, 1)]
        ensures self: Cursor[len, read_pos(at, len, 1)])]
    pub fn u8(&mut self) -> Result<u8, DecodeError> {
        if self.at >= MAX_LEN {
            return Err(DecodeError::TooLong);
        }
        let byte = match self.bytes.get(crate::u8_to_usize(self.at)) {
            Some(byte) => *byte,
            None => return Err(DecodeError::Short),
        };
        self.at += 1;
        Ok(byte)
    }

    /// # 契約
    /// - 拒む: 2 バイトを読めなければ `u8` と同じ誤り
    /// - 後: 次の 2 バイトの小さい順の値を返し、2 つ読み進める @test(sake-cpu::iced any_bytes_agree_with_iced)
    /// - 失敗: 変えうる self.at — 読めた分だけ進む。誤りのとき解読は位置を使わずに捨てる @test(sake-cpu::iced any_bytes_agree_with_iced)
    #[flux_rs::spec(fn(self: &mut Cursor[@len, @at]) -> Result<u16, DecodeError>[can_read(at, len, 2)]
        ensures self: Cursor[len, read_pos(at, len, 2)])]
    pub fn u16(&mut self) -> Result<u16, DecodeError> {
        Ok(u16::from_le_bytes([self.u8()?, self.u8()?]))
    }

    /// # 契約
    /// - 拒む: 4 バイトを読めなければ `u8` と同じ誤り
    /// - 後: 次の 4 バイトの小さい順の値を返し、4 つ読み進める @test(sake-cpu::iced any_bytes_agree_with_iced)
    /// - 失敗: 変えうる self.at — 読めた分だけ進む。誤りのとき解読は位置を使わずに捨てる @test(sake-cpu::iced any_bytes_agree_with_iced)
    #[flux_rs::spec(fn(self: &mut Cursor[@len, @at]) -> Result<u32, DecodeError>[can_read(at, len, 4)]
        ensures self: Cursor[len, read_pos(at, len, 4)])]
    pub fn u32(&mut self) -> Result<u32, DecodeError> {
        Ok(u32::from_le_bytes([self.u8()?, self.u8()?, self.u8()?, self.u8()?]))
    }

    /// 8 ビットの即値を符号拡張して読む。
    #[flux_rs::spec(fn(self: &mut Cursor[@len, @at]) -> Result<u32{v: v < 128 || 4294967168 <= v}, DecodeError>[can_read(at, len, 1)]
        ensures self: Cursor[len, read_pos(at, len, 1)])]
    pub(super) fn i8(&mut self) -> Result<u32, DecodeError> {
        Ok(Width::W8.sign_extend(crate::u8_to_u32(self.u8()?)))
    }

    /// 幅 `width` の即値を読む。
    #[flux_rs::spec(fn(self: &mut Cursor[@len, @at], width: Width[@w]) -> Result<u32{
        v: if w == Width::W8 { v < 256 } else if w == Width::W16 { v < 65536 } else { true }
    }, DecodeError>[
        if w == Width::W8 { can_read(at, len, 1) } else if w == Width::W16 { can_read(at, len, 2) } else { can_read(at, len, 4) }
    ]
        ensures self: Cursor[len,
            if w == Width::W8 { read_pos(at, len, 1) } else if w == Width::W16 { read_pos(at, len, 2) } else { read_pos(at, len, 4) }
        ])]
    pub(super) fn imm(&mut self, width: Width) -> Result<u32, DecodeError> {
        Ok(match width {
            Width::W8 => crate::u8_to_u32(self.u8()?),
            Width::W16 => crate::u16_to_u32(self.u16()?),
            Width::W32 => self.u32()?,
        })
    }

    /// 8 ビットの即値を符号拡張し、幅 `width` に切り詰めて読む。
    #[flux_rs::spec(fn(self: &mut Cursor[@len, @at], width: Width[@w]) -> Result<u32{
        v: if w == Width::W8 { v < 256 } else if w == Width::W16 { v < 65536 } else { true }
    }, DecodeError>[can_read(at, len, 1)]
        ensures self: Cursor[len, read_pos(at, len, 1)])]
    pub(super) fn imm8_as(&mut self, width: Width) -> Result<u32, DecodeError> {
        let value = self.i8()?;
        Ok(match width {
            Width::W8 => value % 256,
            Width::W16 => value % 65_536,
            Width::W32 => value,
        })
    }
}

/// 命令の番号 `opcode` を読んだ後の続きを解読する。
#[flux_rs::spec(fn(cur: Cursor[@len, @at], prefixes: &Prefixes, opcode: u8, eip: u32) -> Result<Inst, DecodeError>
    requires 1 <= at)]
pub(super) fn finish(mut cur: Cursor<'_>, prefixes: &Prefixes, opcode: u8, eip: u32) -> Result<Inst, DecodeError> {
    let op = if opcode == 0x0F { two_byte(&mut cur, prefixes, eip)? } else { one_byte(&mut cur, prefixes, opcode, eip)? };
    Ok(Inst { len: cur.at, op, atomicity: atomicity(prefixes, &op)?, seg: prefixes.seg })
}

/// 命令の終わり (`cur` の現在位置) からの相対で表した分岐先。
#[flux_rs::spec(fn(cur: &Cursor[@len, @at], eip: u32[@e], offset: u32[@o]) -> u32[wrap32(wrap32(e + at) + o)])]
pub(super) fn relative(cur: &Cursor<'_>, eip: u32, offset: u32) -> u32 {
    eip.wrapping_add(crate::u8_to_u32(cur.at)).wrapping_add(offset)
}

/// 命令の終わりから 8 ビットの符号つきの相対で表した分岐先を読む。
#[flux_rs::spec(fn(cur: &mut Cursor[@len, @at], prefixes: &Prefixes, eip: u32) -> Result<u32, DecodeError>
    ensures cur: Cursor[len, #out], at <= out)]
pub(super) fn short_target(cur: &mut Cursor<'_>, prefixes: &Prefixes, eip: u32) -> Result<u32, DecodeError> {
    let offset = cur.i8()?;
    Ok(wrapped(prefixes.wide(), relative(cur, eip, offset)))
}

/// 命令の終わりからオペランドの幅の相対で表した分岐先を読む。
#[flux_rs::spec(fn(cur: &mut Cursor[@len, @at], prefixes: &Prefixes, eip: u32) -> Result<u32, DecodeError>
    ensures cur: Cursor[len, #out], at <= out)]
pub(super) fn near_target(cur: &mut Cursor<'_>, prefixes: &Prefixes, eip: u32) -> Result<u32, DecodeError> {
    let offset = cur.imm(prefixes.wide())?;
    Ok(wrapped(prefixes.wide(), relative(cur, eip, offset)))
}
