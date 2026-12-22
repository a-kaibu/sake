//! 命令の解読: バイト列から [`Inst`] を作る。メモリも CPU の状態も読まない。

pub use sake_cpu::decode::{DecodeError, MAX_LEN};
use sake_cpu::decode::Cursor;

use crate::inst::{AddrSize, Atomicity, Base, Inst, MemRef, Op, Place, Rep, Seg};
use crate::state::{Reg, RegRef, Width};

mod one_byte;
mod mmx;
mod sse;
mod two_byte;

use self::one_byte::one_byte;
use self::two_byte::two_byte;

/// 64 ビットの即値を読む。
///
/// # 契約
/// - 拒む: 8 バイトを読めなければ `TooLong` か `Short`
/// - 後: 次の 8 バイトの小さい順の値を返し、8 つ読み進める
/// - 変える: cur
/// - 失敗: 変えうる cur — 読めた分だけ進む。誤りのとき解読は位置を使わずに捨てる
#[flux_rs::spec(fn(cur: &mut Cursor[@len, @at]) -> Result<u64, DecodeError> ensures cur: Cursor[len, #out], at <= out)]
fn imm64(cur: &mut Cursor<'_>) -> Result<u64, DecodeError> {
    let (low, high) = (cur.u32()?, cur.u32()?);
    Ok(u64::from(low) | (u64::from(high) << 32))
}

/// 8 ビットの即値を 64 ビットへ符号拡張して読む。
///
/// # 契約
/// - 拒む: 次のバイトを読めなければ `TooLong` か `Short`
/// - 後: 次のバイトを符号拡張した値を返し、一つ読み進める
/// - 変える: cur
/// - 失敗: 何も変えない
#[flux_rs::spec(fn(cur: &mut Cursor[@len, @at]) -> Result<u64, DecodeError> ensures cur: Cursor[len, #out], at <= out)]
fn imm8(cur: &mut Cursor<'_>) -> Result<u64, DecodeError> {
    Ok(Width::W8.sign_extend(u64::from(cur.u8()?)))
}

/// 32 ビットの即値を 64 ビットへ符号拡張して読む。
///
/// # 契約
/// - 拒む: 4 バイトを読めなければ `TooLong` か `Short`
/// - 後: 次の 4 バイトを符号拡張した値を返し、4 つ読み進める
/// - 変える: cur
/// - 失敗: 変えうる cur — 読めた分だけ進む。誤りのとき解読は位置を使わずに捨てる
#[flux_rs::spec(fn(cur: &mut Cursor[@len, @at]) -> Result<u64, DecodeError> ensures cur: Cursor[len, #out], at <= out)]
fn imm32(cur: &mut Cursor<'_>) -> Result<u64, DecodeError> {
    Ok(Width::W32.sign_extend(u64::from(cur.u32()?)))
}

/// 幅 `width` の命令の即値を読む (64 ビットの命令の即値は 32 ビット)。
///
/// # 契約
/// - 拒む: 読めなければ `TooLong` か `Short`
/// - 後: 64 ビットへ符号拡張した即値を返し、読んだ分だけ進める
/// - 変える: cur
/// - 失敗: 変えうる cur — 読めた分だけ進む。誤りのとき解読は位置を使わずに捨てる
#[flux_rs::spec(fn(cur: &mut Cursor[@len, @at], width: Width) -> Result<u64, DecodeError> ensures cur: Cursor[len, #out], at <= out)]
fn imm(cur: &mut Cursor<'_>, width: Width) -> Result<u64, DecodeError> {
    match width {
        Width::W8 => imm8(cur),
        Width::W16 => Ok(Width::W16.sign_extend(u64::from(cur.u16()?))),
        Width::W32 | Width::W64 => imm32(cur),
    }
}

/// REX の接頭辞のビット。
#[derive(Clone, Copy)]
struct Rex {
    /// REX がある (番号 4 から 7 の 8 ビットのレジスタが SPL・BPL・SIL・DIL になる)。
    present: bool,
    /// 幅を 64 ビットにする。
    w: bool,
    /// ModRM の reg に足す 8。
    r: u8,
    /// SIB の添字に足す 8。
    x: u8,
    /// ModRM の rm・SIB の基準・命令の番号の中のレジスタに足す 8。
    b: u8,
}

impl Rex {
    const NONE: Rex = Rex { present: false, w: false, r: 0, x: 0, b: 0 };

    /// # 契約
    /// - 後: 0x40 から 0x4F のバイトの下の 4 ビットの W・R・X・B
    ///
    /// 篩型で絞らない: ビットごとに独立な印
    #[flux_rs::spec(fn(u8) -> Rex)]
    const fn new(byte: u8) -> Rex {
        Rex { present: true, w: byte & 8 != 0, r: (byte & 4) << 1, x: (byte & 2) << 2, b: (byte & 1) << 3 }
    }
}

/// 命令の番号の前の接頭辞。
struct Prefixes {
    /// 0x66。
    narrow: bool,
    lock: bool,
    rep: Rep,
    seg: Seg,
    addr: AddrSize,
    rex: Rex,
}

impl Prefixes {
    /// # 契約
    /// - 後: 8 ビットでない命令の幅: REX.W なら 64 ビット、0x66 なら 16 ビット、でなければ 32 ビット
    const fn wide(&self) -> Width {
        match (self.rex.w, self.narrow) {
            (true, _) => Width::W64,
            (false, true) => Width::W16,
            (false, false) => Width::W32,
        }
    }

    /// 番号の最下位のビットが 0 なら 8 ビットの命令。
    ///
    /// # 契約
    /// - 後: 番号 `opcode` が偶数なら 8 ビット、奇数なら `wide`
    ///
    /// 篩型で絞らない: 番号はどの値も受け付ける
    #[flux_rs::spec(fn(&Self, u8) -> Width)]
    const fn width(&self, opcode: u8) -> Width {
        if opcode & 1 == 0 { Width::W8 } else { self.wide() }
    }

    /// スタックを使う命令の幅 (既定が 64 ビットで、32 ビットの形は無い)。
    ///
    /// # 契約
    /// - 後: REX.W が無く 0x66 があれば 16 ビット、でなければ 64 ビット
    const fn stack(&self) -> Width {
        if self.narrow && !self.rex.w { Width::W16 } else { Width::W64 }
    }

    /// # 契約
    /// - 後: 番号 `bits` (REX の拡張を含む) が指す幅 `width` のレジスタ
    ///
    /// 篩型で絞らない: 番号はどの値も受け付ける
    #[flux_rs::spec(fn(&Self, Width, u8) -> RegRef)]
    const fn reg(&self, width: Width, bits: u8) -> RegRef {
        RegRef::from_bits(width, bits, self.rex.present)
    }

    /// 命令の番号の下の 3 ビットが指すレジスタ。
    ///
    /// # 契約
    /// - 後: `opcode` の下の 3 ビットに REX.B を足した番号
    ///
    /// 篩型で絞らない: 番号はどの値も受け付ける
    #[flux_rs::spec(fn(&Self, u8) -> u8)]
    const fn low(&self, opcode: u8) -> u8 {
        (opcode & 7) | self.rex.b
    }
}

/// ModRM の rm の欄。
#[derive(Clone, Copy)]
enum Rm {
    /// レジスタの番号 (REX.B を含む)。
    Reg(u8),
    Mem(MemRef),
}

/// ModRM を読んだ結果。
#[derive(Clone, Copy)]
#[flux_rs::refined_by(field: int)]
struct ModRm {
    /// reg の欄の 3 ビット (命令の種類を選ぶときに使う)。
    #[flux_rs::field({u8[field] | field < 8})]
    field: u8,
    /// reg の欄のレジスタの番号 (REX.R を含む)。
    reg: u8,
    rm: Rm,
}

impl ModRm {
    /// # 契約
    /// - 後: rm の欄が指す、幅 `width` の場所
    const fn place(&self, prefixes: &Prefixes, width: Width) -> Place {
        match self.rm {
            Rm::Reg(bits) => Place::Reg(prefixes.reg(width, bits)),
            Rm::Mem(mem) => Place::Mem(mem),
        }
    }

    /// # 契約
    /// - 拒む: レジスタの形なら `Invalid`
    /// - 後: メモリのオペランド
    const fn memory(&self) -> Result<MemRef, DecodeError> {
        match self.rm {
            Rm::Reg(_) => Err(DecodeError::Invalid),
            Rm::Mem(mem) => Ok(mem),
        }
    }

    /// # 契約
    /// - 後: reg の欄の 64 ビットのレジスタ
    const fn full(&self) -> Reg {
        Reg::from_bits(self.reg)
    }
}

/// ModRM と、続く SIB・変位を読む。
///
/// # 契約
/// - 拒む: 読めなければ `TooLong` か `Short`
/// - 後: reg の欄と rm の欄を返し、ModRM・SIB・変位の分だけ読み進める
/// - 変える: cur
/// - 失敗: 変えうる cur — 読めた分だけ進む。誤りのとき解読は位置を使わずに捨てる
#[flux_rs::spec(fn(cur: &mut Cursor[@len, @at], prefixes: &Prefixes) -> Result<ModRm, DecodeError> ensures cur: Cursor[len, #out], at <= out)]
fn modrm(cur: &mut Cursor<'_>, prefixes: &Prefixes) -> Result<ModRm, DecodeError> {
    let byte = cur.u8()?;
    let (mode, field, low) = (byte >> 6, (byte >> 3) % 8, byte % 8);
    let (reg, rex) = (field | prefixes.rex.r, prefixes.rex);
    if mode == 3 {
        return Ok(ModRm { field, reg, rm: Rm::Reg(low | rex.b) });
    }
    // 番号 4 (RSP・R12) の基準は SIB で書く。mode 0 の番号 5 は RBP・R13 でなく、SIB の外なら RIP、中なら無し。
    let (base, index) = if low == 4 {
        let sib = cur.u8()?;
        let (scale, index, base) = (sib >> 6, ((sib >> 3) & 7) | rex.x, sib & 7);
        let index = if index == 4 { None } else { Some((Reg::from_bits(index), scale)) };
        (if base == 5 && mode == 0 { Base::None } else { Base::Reg(Reg::from_bits(base | rex.b)) }, index)
    } else if low == 5 && mode == 0 {
        (Base::Rip, None)
    } else {
        (Base::Reg(Reg::from_bits(low | rex.b)), None)
    };
    let disp = match (mode, base) {
        (0, Base::Reg(_)) => 0,
        (1, _) => imm8(cur)?,
        _ => imm32(cur)?,
    };
    Ok(ModRm { field, reg, rm: Rm::Mem(MemRef { seg: prefixes.seg, base, index, disp, addr: prefixes.addr }) })
}

/// `rip` から始まる命令を `bytes` (最大 15 バイト) から解読する。
///
/// # 契約
/// - 拒む: 15 バイトを超えれば `TooLong`、途中で尽きれば `Short`、扱わない命令は `Unsupported`、定義されていない命令は `Invalid` @test(sake-x64::iced any_bytes_agree_with_iced)
/// - 後: 命令と長さ。分岐先は `rip` から決まる番地 @test(sake-x64::iced any_bytes_agree_with_iced)
///
/// 篩型で絞らない: バイト列と番地は全ての値を受け付ける (長さの範囲は [`Inst`] の不変条件)
#[flux_rs::spec(fn(&[u8], u64) -> Result<Inst, DecodeError>)]
pub fn decode(bytes: &[u8], rip: u64) -> Result<Inst, DecodeError> {
    let mut cur = Cursor::new(bytes);
    let (prefixes, opcode) = read_prefixes(&mut cur)?;
    let op = if opcode == 0x0F { two_byte(&mut cur, &prefixes, rip)? } else { one_byte(&mut cur, &prefixes, opcode, rip)? };
    if prefixes.lock && !op.lockable() {
        return Err(DecodeError::Invalid);
    }
    // メモリと交換する XCHG は、LOCK が無くても不可分 (Intel SDM の XCHG)。
    let implicit = matches!(op, Op::Xchg { a: Place::Mem(_), .. });
    let atomicity = if prefixes.lock || implicit { Atomicity::Locked } else { Atomicity::Plain };
    Ok(Inst { len: cur.at(), op, atomicity })
}

/// 接頭辞と、命令の番号の最初のバイトを読む。REX は番号の直前にあるものだけが働く。
///
/// # 契約
/// - 拒む: 番号まで読めなければ `TooLong` か `Short`
/// - 後: 接頭辞と番号の最初のバイトを返し、その分だけ読み進める
/// - 変える: cur
/// - 失敗: 変えうる cur — 読めた分だけ進む。誤りのとき解読は位置を使わずに捨てる
#[flux_rs::spec(fn(cur: &mut Cursor[@len, @at]) -> Result<(Prefixes, u8), DecodeError>[#ok] ensures cur: Cursor[len, #out], at <= out, ok => at < out)]
fn read_prefixes(cur: &mut Cursor<'_>) -> Result<(Prefixes, u8), DecodeError> {
    let mut prefixes = Prefixes { narrow: false, lock: false, rep: Rep::None, seg: Seg::Flat, addr: AddrSize::A64, rex: Rex::NONE };
    loop {
        let byte = cur.u8()?;
        let rex = match byte {
            0x40..=0x4F => Rex::new(byte),
            _ => Rex::NONE,
        };
        match byte {
            0x40..=0x4F | 0x26 | 0x2E | 0x36 | 0x3E => {}
            0x66 => prefixes.narrow = true,
            0x67 => prefixes.addr = AddrSize::A32,
            0xF0 => prefixes.lock = true,
            0xF2 => prefixes.rep = Rep::Repne,
            0xF3 => prefixes.rep = Rep::Rep,
            0x64 => prefixes.seg = Seg::Fs,
            0x65 => prefixes.seg = Seg::Gs,
            other => return Ok((prefixes, other)),
        }
        prefixes.rex = rex;
    }
}

/// 次の命令の番地から `offset` だけ離れた分岐先。分岐の変位を読み終えた後に呼ぶ。
///
/// # 契約
/// - 前: 分岐の命令を最後まで読み終えている @caller
/// - 後: `rip` + 読んだ長さ + `offset` (2^64 で回る)
///
/// 篩型で絞らない: 番地は全てのビットの並び
#[flux_rs::spec(fn(&Cursor, u64, u64) -> u64)]
fn relative(cur: &Cursor<'_>, rip: u64, offset: u64) -> u64 {
    rip.wrapping_add(u64::from(cur.at())).wrapping_add(offset)
}

#[cfg(kani)]
pub(crate) mod parts {
    use super::{Cursor, DecodeError, read_prefixes};

    /// 接頭辞を読み、読んだバイトの数と番号を返す。
    pub(crate) fn prefixes(bytes: &[u8]) -> Result<(u8, u8), DecodeError> {
        let mut cur = Cursor::new(bytes);
        let (_, opcode) = read_prefixes(&mut cur)?;
        Ok((cur.at(), opcode))
    }
}
