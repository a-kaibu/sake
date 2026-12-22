//! 命令の解読: バイト列から [`Inst`] を作る。メモリも CPU の状態も読まない。

use crate::inst::{AddrSize, Alu, Atomicity, BitOp, Inst, MemRef, Op, Place, Rep, Seg};
use crate::state::{Reg, RegBits, RegRef, Width};

pub mod mmx;
mod one_byte;
pub mod segmented;
pub mod sse;
mod two_byte;
pub mod x87;

use self::one_byte::one_byte;
use self::two_byte::two_byte;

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
    bytes: &'a [u8],
    #[flux_rs::field(u8[at])]
    at: u8,
    /// 最後に読んだ ModRM のメモリの基底が BP か SP だった (既定のセグメントが SS になる。平らな番地では使わない)。
    stack_based: bool,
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
    /// - 変える: self.at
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
    /// - 変える: self.at
    /// - 失敗: 変えうる self.at — 読めた分だけ進む。誤りのとき解読は位置を使わずに捨てる @test(sake-cpu::iced any_bytes_agree_with_iced)
    #[flux_rs::spec(fn(self: &mut Cursor[@len, @at]) -> Result<u16, DecodeError>[can_read(at, len, 2)]
        ensures self: Cursor[len, read_pos(at, len, 2)])]
    pub fn u16(&mut self) -> Result<u16, DecodeError> {
        Ok(u16::from_le_bytes([self.u8()?, self.u8()?]))
    }

    /// # 契約
    /// - 拒む: 4 バイトを読めなければ `u8` と同じ誤り
    /// - 後: 次の 4 バイトの小さい順の値を返し、4 つ読み進める @test(sake-cpu::iced any_bytes_agree_with_iced)
    /// - 変える: self.at
    /// - 失敗: 変えうる self.at — 読めた分だけ進む。誤りのとき解読は位置を使わずに捨てる @test(sake-cpu::iced any_bytes_agree_with_iced)
    #[flux_rs::spec(fn(self: &mut Cursor[@len, @at]) -> Result<u32, DecodeError>[can_read(at, len, 4)]
        ensures self: Cursor[len, read_pos(at, len, 4)])]
    pub fn u32(&mut self) -> Result<u32, DecodeError> {
        Ok(u32::from_le_bytes([self.u8()?, self.u8()?, self.u8()?, self.u8()?]))
    }

    /// 8 ビットの即値を符号拡張して読む。
    ///
    /// # 契約
    /// - 拒む: 次のバイトを読めなければ `u8` と同じ誤り
    /// - 後: 次のバイトを符号拡張した 32 ビットの値を返し、一つ読み進める
    /// - 変える: self.at
    /// - 失敗: 何も変えない
    #[flux_rs::spec(fn(self: &mut Cursor[@len, @at]) -> Result<u32{v: v < 128 || 4294967168 <= v}, DecodeError>[can_read(at, len, 1)]
        ensures self: Cursor[len, read_pos(at, len, 1)])]
    fn i8(&mut self) -> Result<u32, DecodeError> {
        Ok(Width::W8.sign_extend(crate::u8_to_u32(self.u8()?)))
    }

    /// 幅 `width` の即値を読む。
    ///
    /// # 契約
    /// - 拒む: 幅 `width` のバイト数を読めなければ `u8` と同じ誤り
    /// - 後: 幅 `width` の即値 (小さい順) を返し、その分だけ読み進める
    /// - 変える: self.at
    /// - 失敗: 変えうる self.at — 読めた分だけ進む。誤りのとき解読は位置を使わずに捨てる
    #[flux_rs::spec(fn(self: &mut Cursor[@len, @at], width: Width[@w]) -> Result<u32{
        v: if w == Width::W8 { v < 256 } else if w == Width::W16 { v < 65536 } else { true }
    }, DecodeError>[
        if w == Width::W8 { can_read(at, len, 1) } else if w == Width::W16 { can_read(at, len, 2) } else { can_read(at, len, 4) }
    ]
        ensures self: Cursor[len,
            if w == Width::W8 { read_pos(at, len, 1) } else if w == Width::W16 { read_pos(at, len, 2) } else { read_pos(at, len, 4) }
        ])]
    fn imm(&mut self, width: Width) -> Result<u32, DecodeError> {
        Ok(match width {
            Width::W8 => crate::u8_to_u32(self.u8()?),
            Width::W16 => crate::u16_to_u32(self.u16()?),
            Width::W32 => self.u32()?,
        })
    }

    /// 8 ビットの即値を符号拡張し、幅 `width` に切り詰めて読む。
    ///
    /// # 契約
    /// - 拒む: 次のバイトを読めなければ `u8` と同じ誤り
    /// - 後: 次のバイトを符号拡張して幅 `width` に切り詰めた値を返し、一つ読み進める
    /// - 変える: self.at
    /// - 失敗: 何も変えない
    #[flux_rs::spec(fn(self: &mut Cursor[@len, @at], width: Width[@w]) -> Result<u32{
        v: if w == Width::W8 { v < 256 } else if w == Width::W16 { v < 65536 } else { true }
    }, DecodeError>[can_read(at, len, 1)]
        ensures self: Cursor[len, read_pos(at, len, 1)])]
    fn imm8_as(&mut self, width: Width) -> Result<u32, DecodeError> {
        let value = self.i8()?;
        Ok(match width {
            Width::W8 => value % 256,
            Width::W16 => value % 65_536,
            Width::W32 => value,
        })
    }
}

/// ModRM の r/m の側。
#[derive(Clone, Copy)]
pub enum Rm {
    /// レジスタの番号 (3 ビット)。
    Reg(RegBits),
    /// メモリ。
    Mem(MemRef),
}

impl Rm {
    /// # 契約
    /// - 後: レジスタの番号なら幅 `width` のレジスタのオペランド、メモリならそのメモリ
    const fn place(self, width: Width) -> Place {
        match self {
            Rm::Reg(bits) => Place::Reg(RegRef::from_bits(width, bits)),
            Rm::Mem(mem) => Place::Mem(mem),
        }
    }

    /// メモリのオペランドだけを許す命令のためのもの。レジスタなら命令は定義されていない。
    ///
    /// # 契約
    /// - 拒む: レジスタの形なら `Invalid` (メモリだけを許す命令)
    /// - 後: メモリのオペランド
    const fn memory(self) -> Result<MemRef, DecodeError> {
        match self {
            Rm::Reg(_) => Err(DecodeError::Invalid),
            Rm::Mem(mem) => Ok(mem),
        }
    }
}

/// ModRM (と SIB、変位) を読む。reg の欄の 3 ビットと、r/m の側を返す。番地の幅が 16 ビット (0x67) なら
/// 16 ビットの形 ([`modrm16`]) で読む。
///
/// # 契約
/// - 拒む: ModRM・SIB・変位を読めなければ `u8` と同じ誤り
/// - 後: reg の欄の 3 ビットと、r/m の側 (レジスタの番号か、接頭辞のセグメントと番地の幅のメモリの番地の式) を返し、読んだ分だけ進める
/// - 変える: cur.at, cur.stack_based
/// - 失敗: 変えうる cur.at, cur.stack_based — 読めた分だけ進む。誤りのとき解読は位置を使わずに捨てる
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

/// 基底がスタックのレジスタ (BP・SP) か。SP は 32 ビットの番地だけが基底にする。
///
/// # 契約
/// - 後: `base` が ESP か EBP なら `true` @test(sake-cpu::iced any_bytes_agree_with_iced)
const fn on_the_stack(base: Option<Reg>) -> bool {
    matches!(base, Some(Reg::Esp | Reg::Ebp))
}

/// 16 ビットの番地の ModRM のメモリの形 (SIB は無い): r/m 0 から 7 は BX+SI・BX+DI・BP+SI・BP+DI・SI・DI・
/// BP・BX、mode 0 の r/m 6 は 16 ビットの変位だけ。mode 1 は 8 ビットの変位を符号拡張し、mode 2 は 16 ビット
/// の変位を足す。和は実行のときに 2^16 で回す。
///
/// # 契約
/// - 前: `mode` は 0 から 2、`rm` は 0 から 7 @flux
/// - 拒む: 変位を読めなければ `u8` と同じ誤り
/// - 後: r/m と mode の 16 ビットの番地の式 (基底、倍率 1 の指標、変位、16 ビットの幅) を返し、変位の分だけ進める
/// - 変える: cur.at, cur.stack_based
/// - 失敗: 変えうる cur.at, cur.stack_based — 読めた分だけ進む。誤りのとき解読は位置を使わずに捨てる
#[flux_rs::spec(fn(cur: &mut Cursor[@len, @at], seg: Seg, mode: u8{v: v < 3}, rm: RegBits) -> Result<MemRef, DecodeError>
    ensures cur: Cursor[len, #out], at <= out)]
fn modrm16(cur: &mut Cursor<'_>, seg: Seg, mode: u8, rm: RegBits) -> Result<MemRef, DecodeError> {
    let (base, index) = match rm {
        0 => (Some(Reg::Ebx), Some(Reg::Esi)),
        1 => (Some(Reg::Ebx), Some(Reg::Edi)),
        2 => (Some(Reg::Ebp), Some(Reg::Esi)),
        3 => (Some(Reg::Ebp), Some(Reg::Edi)),
        4 => (Some(Reg::Esi), None),
        5 => (Some(Reg::Edi), None),
        6 if mode == 0 => (None, None),
        6 => (Some(Reg::Ebp), None),
        _ => (Some(Reg::Ebx), None),
    };
    let disp = match mode {
        0 if base.is_none() => u32::from(cur.u16()?),
        0 => 0,
        1 => cur.i8()?,
        _ => u32::from(cur.u16()?),
    };
    cur.stack_based = on_the_stack(base);
    Ok(MemRef { seg, base, index: index.map(|reg| (reg, 0)), disp, addr: AddrSize::A16 })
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
    ///
    /// # 契約
    /// - 後: 8 ビットでない方の幅 (0x66 があれば 16、無ければ 32 ビット)
    #[flux_rs::spec(fn(self: &Self[@narrow]) -> Width[if narrow { Width::W16 } else { Width::W32 }])]
    const fn wide(&self) -> Width {
        if self.narrow { Width::W16 } else { Width::W32 }
    }

    /// 最下位ビットが 0 なら 8 ビット、1 なら [`Prefixes::wide`] の命令の幅。
    ///
    /// # 契約
    /// - 後: 番号の最下位ビットが 0 なら 8 ビット、1 なら [`Prefixes::wide`]
    #[flux_rs::spec(fn(self: &Self[@narrow], opcode: u8[@op]) -> Width[
        if op % 2 == 0 { Width::W8 } else if narrow { Width::W16 } else { Width::W32 }
    ])]
    const fn width(&self, opcode: u8) -> Width {
        match opcode % 2 { 0 => Width::W8, _ => self.wide() }
    }

    /// スタックや EIP を 16 ビットで扱う形は、この実行器の対応範囲に無い。
    ///
    /// # 契約
    /// - 拒む: 0x66 があれば `Unsupported` (スタックや EIP を 16 ビットで扱う形)
    /// - 後: なし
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
/// - 変える: cur.at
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

/// 命令の番号 `opcode` を読んだ後の続きを解読する。
///
/// # 契約
/// - 前: `cur` は接頭辞と番号 `opcode` を読み終えた位置 @caller
/// - 拒む: 続きを解読できなければその誤り、LOCK を付けられない命令に LOCK があれば `Invalid`
/// - 後: 命令の長さ (読み終えた位置)・意味・不可分か (LOCK か、メモリと交換する XCHG なら不可分)・セグメントを替える接頭辞
#[flux_rs::spec(fn(cur: Cursor[@len, @at], prefixes: &Prefixes, opcode: u8, eip: u32) -> Result<Inst, DecodeError>
    requires 1 <= at)]
fn finish(mut cur: Cursor<'_>, prefixes: &Prefixes, opcode: u8, eip: u32) -> Result<Inst, DecodeError> {
    let op = if opcode == 0x0F { two_byte(&mut cur, prefixes, eip)? } else { one_byte(&mut cur, prefixes, opcode, eip)? };
    Ok(Inst { len: cur.at, op, atomicity: atomicity(prefixes, &op)?, seg: prefixes.seg })
}

/// 命令 `op` が不可分か。
///
/// # 契約
/// - 拒む: LOCK を付けられない命令に LOCK があれば `Invalid`
/// - 後: LOCK があるか、メモリと交換する XCHG なら不可分
fn atomicity(prefixes: &Prefixes, op: &Op) -> Result<Atomicity, DecodeError> {
    if prefixes.lock && !lockable(op) {
        return Err(DecodeError::Invalid);
    }
    // メモリと交換する XCHG は、LOCK が無くても不可分 (Intel SDM の XCHG)。
    let implicit = matches!(op, Op::Xchg { a: Place::Mem(_), .. });
    Ok(if prefixes.lock || implicit { Atomicity::Locked } else { Atomicity::Plain })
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

/// LOCK を付けてよい命令か (メモリを読んで書き換えるものだけ)。
///
/// # 契約
/// - 後: メモリを読んで書き換える命令 (CMP・TEST・BT を除く) なら `true`
fn lockable(op: &Op) -> bool {
    let memory = |place: &Place| matches!(place, Place::Mem(_));
    match op {
        Op::Alu { op, dst, .. } => memory(dst) && *op != Alu::Cmp,
        Op::Unary { dst, .. } | Op::Xadd { dst, .. } | Op::Cmpxchg { dst, .. } => memory(dst),
        Op::CmpxchgPair { .. } => true,
        Op::Xchg { a, .. } => memory(a),
        Op::Bit { op, base, .. } => memory(base) && *op != BitOp::Test,
        Op::Test { .. }
        | Op::Mov { .. }
        | Op::MovExtend { .. }
        | Op::Lea { .. }
        | Op::MulDiv { .. }
        | Op::Imul { .. }
        | Op::Shift { .. }
        | Op::DoubleShift { .. }
        | Op::BitScan { .. }
        | Op::Bswap { .. }
        | Op::Setcc { .. }
        | Op::Cmov { .. }
        | Op::Push { .. }
        | Op::Pop { .. }
        | Op::Pushad { .. }
        | Op::Popad { .. }
        | Op::Pushf { .. }
        | Op::Popf { .. }
        | Op::Lahf
        | Op::Sahf
        | Op::Flag(_)
        | Op::Extend { .. }
        | Op::SignSplit { .. }
        | Op::Xlat { .. }
        | Op::Call { .. }
        | Op::Jmp { .. }
        | Op::Jcc { .. }
        | Op::Loop { .. }
        | Op::Ret { .. }
        | Op::Leave
        | Op::Str { .. }
        | Op::Nop
        | Op::Trap(_)
        | Op::Into
        | Op::X87(_)
        | Op::Sse(_)
        | Op::Mmx(_)
        | Op::Cpuid
        | Op::Rdtsc
        | Op::StoreSegment { .. }
        | Op::LoadSegment { .. } => false,
    }
}

/// 命令の終わり (`cur` の現在位置) からの相対で表した分岐先。
///
/// # 契約
/// - 前: `cur` は命令の終わりの位置 @caller
/// - 後: `eip` + 命令の長さ + `offset` (2^32 で回る)
#[flux_rs::spec(fn(cur: &Cursor[@len, @at], eip: u32[@e], offset: u32[@o]) -> u32[wrap32(wrap32(e + at) + o)])]
fn relative(cur: &Cursor<'_>, eip: u32, offset: u32) -> u32 {
    eip.wrapping_add(crate::u8_to_u32(cur.at)).wrapping_add(offset)
}

/// 位置 `offset` を幅 `width` で回したもの。
///
/// # 契約
/// - 後: 幅が 16 ビットなら `offset` の下位 16 ビット、32 ビットなら `offset`
///
/// 篩型で絞らない: ビットの切り出しの値は篩型に載らない
#[flux_rs::spec(fn(Width, u32) -> u32)]
const fn wrapped(width: Width, offset: u32) -> u32 {
    offset & width.mask()
}

/// 命令の終わりから 8 ビットの符号つきの相対で表した分岐先を読む。
///
/// # 契約
/// - 拒む: 次のバイトを読めなければ `u8` と同じ誤り
/// - 後: 命令の終わり + 相対 (オペランドの幅で回る) を返し、一つ読み進める
/// - 変える: cur.at
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 分岐先は 2^16 か 2^32 で回る値で、添字には使わない
#[flux_rs::spec(fn(cur: &mut Cursor[@len, @at], prefixes: &Prefixes, eip: u32) -> Result<u32, DecodeError>
    ensures cur: Cursor[len, #out], at <= out)]
fn short_target(cur: &mut Cursor<'_>, prefixes: &Prefixes, eip: u32) -> Result<u32, DecodeError> {
    let offset = cur.i8()?;
    Ok(wrapped(prefixes.wide(), relative(cur, eip, offset)))
}

/// 命令の終わりからオペランドの幅の相対で表した分岐先を読む。
///
/// # 契約
/// - 拒む: 相対を読めなければ `u8` と同じ誤り
/// - 後: 命令の終わり + 相対 (オペランドの幅で回る) を返し、その分だけ読み進める
/// - 変える: cur.at
/// - 失敗: 変えうる cur.at — 読めた分だけ進む。誤りのとき解読は位置を使わずに捨てる
///
/// 篩型で絞らない: 分岐先は 2^16 か 2^32 で回る値で、添字には使わない
#[flux_rs::spec(fn(cur: &mut Cursor[@len, @at], prefixes: &Prefixes, eip: u32) -> Result<u32, DecodeError>
    ensures cur: Cursor[len, #out], at <= out)]
fn near_target(cur: &mut Cursor<'_>, prefixes: &Prefixes, eip: u32) -> Result<u32, DecodeError> {
    let offset = cur.imm(prefixes.wide())?;
    Ok(wrapped(prefixes.wide(), relative(cur, eip, offset)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 番号の順のレジスタ (ModRM・SIB の 3 ビットの欄の値)。
    const REGS: [Reg; 8] = [Reg::Eax, Reg::Ecx, Reg::Edx, Reg::Ebx, Reg::Esp, Reg::Ebp, Reg::Esi, Reg::Edi];

    /// 32 ビットの番地の ModRM・SIB の欄は、ビットの位置 (ModRM は mod 7-6・reg 5-3・r/m 2-0、SIB は
    /// scale 7-6・index 5-3・base 2-0) から読む。全ての ModRM と代表の SIB で、変位の読み方も確かめる。
    #[test]
    fn modrm_and_sib_fields_come_from_their_bit_positions() {
        let prefixes = Prefixes { narrow: false, size_prefix: false, lock: false, rep: Rep::None, seg: Seg::Flat, addr: AddrSize::A32 };
        for byte in 0..=u8::MAX {
            for sib in [0x00u8, 0x24, 0x4C, 0x65, 0x9D, 0xA5, 0xE3, 0xFF] {
                let bytes = [byte, sib, 0x88, 0x56, 0x34, 0x12, 0x9A, 0xBC];
                let mut cur = Cursor::new(&bytes);
                let (reg, rm) = modrm(&mut cur, &prefixes).unwrap();
                let (mode, field, low) = (byte >> 6, (byte >> 3) & 7, byte & 7);
                assert_eq!(reg, field, "{byte:#x}");
                match rm {
                    Rm::Reg(number) => assert_eq!((mode, number), (3, low), "{byte:#x}"),
                    Rm::Mem(mem) => {
                        let (base, index, at) = if low == 4 {
                            let (scale, index, base) = (sib >> 6, (sib >> 3) & 7, sib & 7);
                            let base = if base == 5 && mode == 0 { None } else { Some(REGS[usize::from(base)]) };
                            (base, (index != 4).then(|| (REGS[usize::from(index)], scale)), 2)
                        } else if low == 5 && mode == 0 {
                            (None, None, 1)
                        } else {
                            (Some(REGS[usize::from(low)]), None, 1)
                        };
                        let word = u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
                        let disp = match mode {
                            0 if base.is_none() => word,
                            0 => 0,
                            1 => i32::from(i8::from_le_bytes([bytes[at]])).cast_unsigned(),
                            _ => word,
                        };
                        assert_eq!((mem.base, mem.index, mem.disp, mem.addr), (base, index, disp, AddrSize::A32), "{byte:#x} {sib:#x}");
                    }
                }
            }
        }
    }

    /// 8 ビットの即値は符号を拡張してから幅に切る。
    #[test]
    fn eight_bit_immediates_are_sign_extended_then_cut_to_the_width() {
        for (byte, want) in [(0x80u8, [0x80u32, 0xFF80, 0xFFFF_FF80]), (0x7F, [0x7F, 0x7F, 0x7F]), (0xFF, [0xFF, 0xFFFF, 0xFFFF_FFFF])] {
            let got = [Width::W8, Width::W16, Width::W32].map(|width| Cursor::new(&[byte]).imm8_as(width).unwrap());
            assert_eq!(got, want, "{byte:#x}");
        }
    }
}
