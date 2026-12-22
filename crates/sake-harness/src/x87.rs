//! x87 の試験の命令の列と入口の状態: 持ち上げる x87 の命令 (メモリの相手は `[EBX + disp8]`) を並べ、x87 のレジスタ・空きの印・
//! TOP・状態語・制御語と、データの領域の浮動小数点数・整数を、多くは最適化の段が速く計算できる形 (64 ビットの浮動小数点数で
//! 正確に表せる値、53 ビットの精度・最も近い値への丸め・全ての例外を隠す制御語、PE が立った状態語) に、ときどき無作為な形
//! (非正規化数・NaN・無限大・受け付けない形・隠していない例外・待っている例外・他の精度と丸め) にする。

use sake_cpu::f80::F80;
use sake_cpu::fpu::{Fpu, Parts};
use sake_cpu::Cpu;

use crate::{Ram, Rng, fill_near_ebx, float_bits, float_entry};

/// x87 の命令の形: (番号のバイト、ModRM の reg の欄 (レジスタの形なら ModRM そのものの上位)、メモリの形か)。
/// レジスタの形は ModRM が `0xC0 | 下位 6 ビット` で、`low` の範囲から選ぶ。
const MEMORY_FORMS: [(u8, u8); 38] = [
    // FLD m32・FST m32・FSTP m32・FLDCW・FNSTCW
    (0xD9, 0),
    (0xD9, 2),
    (0xD9, 3),
    (0xD9, 5),
    (0xD9, 7),
    // FILD m32・FISTTP m32・FIST m32・FISTP m32
    (0xDB, 0),
    (0xDB, 1),
    (0xDB, 2),
    (0xDB, 3),
    // FLD m64・FISTTP m64・FST m64・FSTP m64・FNSTSW m16
    (0xDD, 0),
    (0xDD, 1),
    (0xDD, 2),
    (0xDD, 3),
    (0xDD, 7),
    // FILD m16・FISTTP m16・FIST m16・FISTP m16・FILD m64・FISTP m64
    (0xDF, 0),
    (0xDF, 1),
    (0xDF, 2),
    (0xDF, 3),
    (0xDF, 5),
    (0xDF, 7),
    // 四則と比べる命令の m32・m64・m32int・m16int
    (0xD8, 0),
    (0xD8, 1),
    (0xD8, 2),
    (0xD8, 3),
    (0xD8, 4),
    (0xD8, 5),
    (0xD8, 6),
    (0xD8, 7),
    (0xDC, 0),
    (0xDC, 1),
    (0xDC, 3),
    (0xDC, 4),
    (0xDC, 6),
    (0xDC, 7),
    (0xDA, 0),
    (0xDA, 3),
    (0xDE, 1),
    (0xDE, 5),
];

/// レジスタの形 (番号のバイトと ModRM)。`i` の欄 (下位 3 ビット) は無作為に選ぶ。
const REGISTER_FORMS: [(u8, u8); 34] = [
    // FLD ST(i)・FXCH
    (0xD9, 0xC0),
    (0xD9, 0xC8),
    // FST ST(i)・FSTP ST(i)・FUCOM・FUCOMP
    (0xDD, 0xD0),
    (0xDD, 0xD8),
    (0xDD, 0xE0),
    (0xDD, 0xE8),
    // ST(0) op ST(i) (FADD・FMUL・FCOM・FCOMP・FSUB・FSUBR・FDIV・FDIVR)
    (0xD8, 0xC0),
    (0xD8, 0xC8),
    (0xD8, 0xD0),
    (0xD8, 0xD8),
    (0xD8, 0xE0),
    (0xD8, 0xE8),
    (0xD8, 0xF0),
    (0xD8, 0xF8),
    // ST(i) op ST(0)
    (0xDC, 0xC0),
    (0xDC, 0xC8),
    (0xDC, 0xE0),
    (0xDC, 0xF8),
    // ST(i) op ST(0) して下ろす
    (0xDE, 0xC0),
    (0xDE, 0xC8),
    (0xDE, 0xE8),
    (0xDE, 0xF0),
    // FCMOVB・FCMOVE・FCMOVBE・FCMOVU・FCMOVNB・FCMOVNE・FCMOVNBE・FCMOVNU
    (0xDA, 0xC0),
    (0xDA, 0xC8),
    (0xDA, 0xD0),
    (0xDA, 0xD8),
    (0xDB, 0xC0),
    (0xDB, 0xC8),
    (0xDB, 0xD0),
    (0xDB, 0xD8),
    // FUCOMI・FCOMI・FUCOMIP・FCOMIP
    (0xDB, 0xE8),
    (0xDB, 0xF0),
    (0xDF, 0xE8),
    (0xDF, 0xF0),
];

/// 一つの相手の無い命令 (ModRM の形の 2 バイト): FCHS・FABS・FTST・FLD1・FLDZ・FSQRT・FRNDINT・FNOP・FNSTSW AX・FUCOMPP・FCOMPP、
/// ときどき持ち上げない FXAM・FLDPI。
const FIXED: [[u8; 2]; 13] = [[0xD9, 0xE0], [0xD9, 0xE1], [0xD9, 0xE4], [0xD9, 0xE8], [0xD9, 0xEE], [0xD9, 0xFA], [0xD9, 0xFC], [0xD9, 0xD0], [0xDF, 0xE0], [0xDA, 0xE9], [0xDE, 0xD9], [0xD9, 0xE5], [0xD9, 0xEB]];

/// x87 の命令 (ときどき FWAIT、EFLAGS を変える SAHF・CMP EAX, ECX と、持ち上げない形) を `count` 個並べた列。メモリの相手は
/// `[EBX + disp8]` (多くは 8 の倍数)。
pub fn x87_program(rng: &mut Rng, count: usize) -> Vec<u8> {
    let mut bytes = Vec::new();
    for _ in 0..count {
        match rng.below(16) {
            0..=5 => {
                let (opcode, reg) = rng.pick(&MEMORY_FORMS).unwrap_or((0xD9, 0));
                let disp = if rng.below(4) == 0 { rng.byte() } else { rng.byte() & 0xF8 };
                bytes.extend([opcode, 0x43 | (reg << 3), disp]);
            }
            6..=11 => {
                let (opcode, modrm) = rng.pick(&REGISTER_FORMS).unwrap_or((0xD9, 0xC0));
                let i = if rng.below(3) == 0 { 0 } else { rng.byte() & 3 };
                bytes.extend([opcode, modrm | i]);
            }
            12 | 13 => bytes.extend(rng.pick(&FIXED).unwrap_or([0xD9, 0xD0])),
            // FWAIT
            14 => bytes.push(0x9B),
            // SAHF か CMP EAX, ECX
            _ => {
                if rng.chance() {
                    bytes.push(0x9E);
                } else {
                    bytes.extend([0x39, 0xC8]);
                }
            }
        }
    }
    bytes
}

/// 無作為な MMX の命令一つ: 接頭辞の無い MMX の番号と CVTPI2PS・CVTPS2PI の命令 (6 回に 1 回は EMMS、メモリの相手は
/// `[EBX + disp8]`)。
fn mmx_instruction(rng: &mut Rng) -> Vec<u8> {
    if rng.below(6) == 0 {
        return vec![0x0F, 0x77];
    }
    loop {
        let opcode = match rng.below(4) {
            0 => rng.pick(&[0x2Au8, 0x2C, 0x2D, 0x6E, 0x6F, 0x7E, 0x7F, 0x70, 0x71, 0x72, 0x73, 0xC4, 0xC5, 0xD7, 0xE7]).unwrap_or(0x6F),
            1 => 0x60 | (rng.byte() & 0x0F),
            2 => 0xD0 | (rng.byte() & 0x0F),
            _ => 0xE0 | (rng.byte() & 0x1F),
        };
        let reg = rng.byte() & 7;
        let mut one = vec![0x0F, opcode];
        if rng.chance() {
            let disp = if rng.below(4) == 0 { rng.byte() } else { rng.byte() & 0xF8 };
            one.extend([0x43 | (reg << 3), disp]);
        } else {
            one.push(0xC0 | (reg << 3) | (rng.byte() & 7));
        }
        one.push(if rng.chance() { rng.byte() } else { rng.byte() & 0x1F });
        if let Ok(inst) = sake_cpu::decode::decode(&one, 0)
            && matches!(inst.op, sake_cpu::inst::Op::Mmx(_))
        {
            one.truncate(usize::from(inst.len));
            return one;
        }
    }
}

/// x87 と MMX の命令を混ぜた列 (MM レジスタが x87 のレジスタに重なることと、TOP・空きの印の移りを、最適化の段の x87 と MMX の
/// 値の持ち方と行き来させる)。半分は [`x87_program`] の命令一つ、残りは MMX の命令一つ。
pub fn mmx_program(rng: &mut Rng, count: usize) -> Vec<u8> {
    let mut bytes = Vec::new();
    while bytes.len() < count.saturating_mul(4) && count > 0 {
        let one = if rng.chance() { x87_program(rng, 1) } else { mmx_instruction(rng) };
        bytes.extend(one);
    }
    bytes
}

/// 持ち上げる MMX の命令だけを `count` 個並べた列 (ときどき EFLAGS を変える CMP EAX, ECX を挟む)。
pub fn mmx_run(rng: &mut Rng, count: usize) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut placed = 0usize;
    while placed < count {
        if rng.below(12) == 0 {
            bytes.extend([0x39, 0xC8]);
            continue;
        }
        let one = mmx_instruction(rng);
        // XMM に触れる変換 (0x2A・0x2C・0x2D) と MASKMOVQ (0xF7) は持ち上げない。
        if one.get(1).is_some_and(|opcode| !matches!(opcode, 0x2A | 0x2C | 0x2D | 0xF7)) {
            bytes.extend(one);
            placed = placed.saturating_add(1);
        }
    }
    bytes
}

/// MM の試験の 64 ビットの値: 欄の幅の端の値 (0・1・最大・最小) の並び、小さなシフトの量、無作為なビット。
fn packed_bits(rng: &mut Rng) -> u64 {
    match rng.below(4) {
        0 => rng.next(),
        1 => rng.next() & 0x3F,
        _ => {
            let mut value = 0u64;
            for _ in 0..4 {
                let lane = rng.pick(&[0u16, 1, 0x7F, 0x80, 0xFF, 0x7FFF, 0x8000, 0x8001, 0xFFFF, 0x0100]).unwrap_or(0);
                value = (value << 16) | u64::from(if rng.below(3) == 0 { rng.half() } else { lane });
            }
            value
        }
    }
}

/// MMX の試験の入口の状態: [`x87_entry`] の状態のうち、`[EBX - 128, EBX + 128)` に [`packed_bits`] の値を置き、4 回に 3 回は
/// 全てのレジスタを MMX の命令の後の形 (仮数が [`packed_bits`] の値、符号と指数が全て 1) にする。残りは x87 の値のまま
/// (倍精度のビットで受け渡す値を MMX の命令が読む)。
pub fn mmx_entry(rng: &mut Rng, ram: &mut Ram, code: &[u8]) -> Cpu {
    let mut cpu = x87_entry(rng, ram, code);
    fill_near_ebx(rng, ram, &cpu, packed_bits);
    if rng.below(4) != 0 {
        let mut parts = cpu.fpu.parts();
        for reg in &mut parts.regs {
            *reg = F80 { significand: packed_bits(rng), sign_exponent: 0xFFFF };
        }
        cpu.fpu.set_parts(parts);
    }
    cpu
}

/// x87 のレジスタに置く値: 多くは 64 ビットの浮動小数点数で正確に表せる値 ([`float_bits`] の 0・無限大・NaN・非正規化数を
/// 含む)、ときどき 80 ビットだけの値 (64 ビットに収まらない仮数・指数、非正規化数、受け付けない形)。
fn register_value(rng: &mut Rng, exact: bool) -> F80 {
    if exact || rng.below(4) != 0 {
        return F80::from_f64_bits(float_bits(rng, true)).value;
    }
    match rng.below(4) {
        0 => F80 { significand: rng.next() | (1 << 63), sign_exponent: u16::from(rng.byte() & 0x1F).wrapping_add(0x3FF0) },
        1 => F80 { significand: rng.next() & !(1 << 63), sign_exponent: 0 },
        2 => F80 { significand: rng.next() & !(1 << 63), sign_exponent: rng.half() & 0x7FFF },
        _ => F80 { significand: rng.next() | (1 << 63), sign_exponent: rng.half() },
    }
}

/// x87 の試験の入口の状態。
///
/// `ram` の命令の領域の初めに `code` を置き、[`entry`] の状態とデータの領域の無作為な値に加えて、
/// EBX をデータの領域 (頁の境と終わりの近くを含む) に、`[EBX - 128, EBX + 128)` に浮動小数点数と整数を置く。x87 は、4 回に
/// 3 回は速く計算できる形 (制御語 0x027F、PE が立った状態語、64 ビットで正確な値、TOP から下の 0 から 6 個が空きでない)、
/// 他は無作為な形にする。
pub fn x87_entry(rng: &mut Rng, ram: &mut Ram, code: &[u8]) -> Cpu {
    let mut cpu = float_entry(rng, ram, code, 0x40, 7);
    fill_near_ebx(rng, ram, &cpu, |rng| match rng.below(4) {
        0 | 1 => float_bits(rng, true),
        2 => float_bits(rng, false) | (float_bits(rng, false) << 32),
        // 小さな整数 (FILD・FICOM の相手と、FLDCW の制御語になりうる値)。
        _ => {
            let small = [rng.next() & 0xFFFF, 0x027F | (rng.next() & 0x0C00), u64::from(rng.word() & 0x3FF)];
            rng.pick(&small).unwrap_or(0)
        }
    });
    let fast = rng.below(4) != 0;
    let top = rng.byte() & 7;
    let mut regs = [F80::ZERO; 8];
    for value in &mut regs {
        *value = register_value(rng, fast);
    }
    let empty = if fast {
        // TOP から上 (ST(0) から) の `full` 個が空きでない。
        let full = rng.pick(&[0u32, 1, 2, 3, 4, 5, 6]).unwrap_or(0);
        let mask = u8::MAX.checked_shr(8u32.saturating_sub(full)).unwrap_or(0);
        !mask.rotate_left(u32::from(top))
    } else {
        rng.byte()
    };
    let (status, control) = if fast {
        // PE は 8 回に 7 回立てる (立っていなければ最適化の段は丸める計算で抜ける)。条件の符号は無作為。
        let precision = if rng.below(8) == 0 { 0 } else { 0x20 };
        let conditions = rng.half() & 0x4700;
        let control = rng.pick(&[0x027F, 0x027F, 0x027F, 0x0A7F, 0x0E7F, 0x067F]).unwrap_or(0x027F);
        (precision | conditions, control)
    } else {
        (rng.half() & 0x477F, (rng.half() & 0x1F3F) | if rng.chance() { 0x3F } else { 0 })
    };
    let mut fpu = Fpu::INIT;
    fpu.set_parts(Parts { regs, empty, top, status, control, last_ip: rng.word() });
    cpu.fpu = fpu;
    cpu
}
