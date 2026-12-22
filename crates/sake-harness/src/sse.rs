//! SSE・SSE2 の命令の無作為な列。

use crate::Rng;

/// 書いてよい整数のレジスタ (EAX・ECX・EDX・ESI・EDI。EBX・ESP・EBP は番地に使う) のどれか。
fn writable(rng: &mut Rng) -> u8 {
    [0, 1, 2, 6, 7, 0, 1, 2].get(usize::from(rng.byte() & 7)).copied().unwrap_or(0)
}

/// 持ち上げる SSE・SSE2 の命令 (スカラーとパックの浮動小数点の演算を含む) を `count` 個並べた列。メモリのオペランドは
/// `[EBX + disp8]`。整数のレジスタを書く変換は EAX・ECX・EDX・ESI・EDI だけを書く (EBX・ESP・EBP は番地に使う)。
pub fn sse_program(rng: &mut Rng, count: usize) -> Vec<u8> {
    // (接頭辞 (0 は無し)、2 バイト目、メモリだけか、レジスタの側が整数のレジスタか、r/m が整数のレジスタになりうるか)
    const FORMS: [(u8, u8, bool, bool, bool); 84] = [
        (0, 0x28, false, false, false),
        (0, 0x29, false, false, false),
        (0, 0x10, false, false, false),
        (0, 0x11, false, false, false),
        (0x66, 0x28, false, false, false),
        (0x66, 0x29, false, false, false),
        (0x66, 0x6F, false, false, false),
        (0x66, 0x7F, false, false, false),
        (0xF3, 0x6F, false, false, false),
        (0xF3, 0x7F, false, false, false),
        (0xF3, 0x10, false, false, false),
        (0xF3, 0x11, false, false, false),
        (0xF2, 0x10, false, false, false),
        (0xF2, 0x11, false, false, false),
        (0x66, 0x6E, false, false, true),
        (0x66, 0x7E, false, false, true),
        (0xF3, 0x7E, false, false, false),
        (0x66, 0xD6, false, false, false),
        (0, 0xC3, true, true, false),
        (0, 0x54, false, false, false),
        (0, 0x55, false, false, false),
        (0, 0x56, false, false, false),
        (0, 0x57, false, false, false),
        (0x66, 0xEF, false, false, false),
        (0x66, 0xDF, false, false, false),
        (0xF3, 0x58, false, false, false),
        (0xF3, 0x59, false, false, false),
        (0xF3, 0x5C, false, false, false),
        (0xF3, 0x5E, false, false, false),
        (0xF3, 0x51, false, false, false),
        (0xF2, 0x58, false, false, false),
        (0xF2, 0x59, false, false, false),
        (0xF2, 0x5C, false, false, false),
        (0xF2, 0x5E, false, false, false),
        (0xF2, 0x51, false, false, false),
        (0xF3, 0x2A, false, false, true),
        (0xF2, 0x2A, false, false, true),
        (0xF3, 0x2D, false, true, false),
        (0xF2, 0x2C, false, true, false),
        (0, 0x14, false, false, false),
        (0xF3, 0x5D, false, false, false),
        (0xF3, 0x5F, false, false, false),
        (0xF2, 0x5D, false, false, false),
        (0xF2, 0x5F, false, false, false),
        (0, 0x58, false, false, false),
        (0, 0x59, false, false, false),
        (0, 0x5C, false, false, false),
        (0, 0x5E, false, false, false),
        (0, 0x51, false, false, false),
        (0, 0x5D, false, false, false),
        (0, 0x5F, false, false, false),
        (0x66, 0x58, false, false, false),
        (0x66, 0x59, false, false, false),
        (0x66, 0x5C, false, false, false),
        (0x66, 0x5E, false, false, false),
        (0x66, 0x51, false, false, false),
        (0x66, 0x5D, false, false, false),
        (0x66, 0x5F, false, false, false),
        (0, 0x12, false, false, false),
        (0, 0x13, true, false, false),
        (0x66, 0x12, true, false, false),
        (0x66, 0x13, true, false, false),
        (0, 0x16, false, false, false),
        (0x66, 0x16, true, false, false),
        (0, 0x17, true, false, false),
        (0x66, 0x17, true, false, false),
        (0, 0x15, false, false, false),
        (0x66, 0x14, false, false, false),
        (0x66, 0x15, false, false, false),
        (0x66, 0x60, false, false, false),
        (0x66, 0x61, false, false, false),
        (0x66, 0x62, false, false, false),
        (0x66, 0x68, false, false, false),
        (0x66, 0x69, false, false, false),
        (0x66, 0x6A, false, false, false),
        (0x66, 0x6C, false, false, false),
        (0x66, 0x6D, false, false, false),
        (0x66, 0xFE, false, false, false),
        (0x66, 0xD4, false, false, false),
        (0x66, 0xFA, false, false, false),
        (0x66, 0xFB, false, false, false),
        (0x66, 0x76, false, false, false),
        (0x66, 0x66, false, false, false),
        (0xF3, 0xE6, false, false, false),
    ];
    let mut bytes = Vec::new();
    for _ in 0..count {
        if rng.below(4) == 0 {
            sse_selected(rng, &mut bytes);
            continue;
        }
        let Some((prefix, opcode, mem_only, int_reg, int_rm)) = rng.pick(&FORMS) else { continue };
        if prefix != 0 {
            bytes.push(prefix);
        }
        bytes.extend([0x0F, opcode]);
        let reg = if int_reg && !mem_only { writable(rng) } else { rng.byte() & 7 };
        if mem_only || rng.below(3) == 0 {
            // [EBX + disp8]: disp8 は 4 の倍数が多い。
            let disp = if rng.below(4) == 0 { rng.byte() } else { rng.byte() & 0xFC };
            bytes.extend([0x43 | (reg << 3), disp]);
        } else {
            let rm = if int_rm { writable(rng) } else { rng.byte() & 7 };
            bytes.push(0xC0 | (reg << 3) | rm);
        }
    }
    bytes
}

/// 即値で欄か量を選ぶ命令、レジスタだけの命令、STMXCSR・PREFETCH のどれか一つを `bytes` へ足す。
///
/// # 契約
/// - 後: 一つの命令の符号を `bytes` の末尾へ足す。書く整数のレジスタは EBX・ESP・EBP でなく、メモリのオペランドは \[EBX + disp8\]
/// - 変える: rng, bytes
fn sse_selected(rng: &mut Rng, bytes: &mut Vec<u8>) {
    /// reg の欄に置くもの。
    #[derive(Clone, Copy)]
    enum Field {
        /// XMM の番号。
        Xmm,
        /// 書く整数のレジスタの番号。
        Int,
        /// 命令を選ぶ決まった番号。
        Number(u8),
    }
    /// r/m に置けるもの。
    #[derive(Clone, Copy)]
    enum Rm {
        /// XMM レジスタ。
        Xmm,
        /// レジスタ (読む XMM か整数のレジスタ) かメモリ。
        Any,
        /// メモリ。
        Mem,
    }
    // (接頭辞 (0 は無し)、2 バイト目、reg の欄、r/m、即値を持つか)
    const FORMS: [(u8, u8, Field, Rm, bool); 22] = [
        (0, 0xC6, Field::Xmm, Rm::Any, true),
        (0x66, 0xC6, Field::Xmm, Rm::Any, true),
        (0x66, 0x70, Field::Xmm, Rm::Any, true),
        (0xF2, 0x70, Field::Xmm, Rm::Any, true),
        (0xF3, 0x70, Field::Xmm, Rm::Any, true),
        (0x66, 0xC4, Field::Xmm, Rm::Any, true),
        (0x66, 0xC5, Field::Int, Rm::Xmm, true),
        (0, 0x50, Field::Int, Rm::Xmm, false),
        (0x66, 0x50, Field::Int, Rm::Xmm, false),
        (0x66, 0xD7, Field::Int, Rm::Xmm, false),
        (0x66, 0x71, Field::Number(2), Rm::Xmm, true),
        (0x66, 0x71, Field::Number(4), Rm::Xmm, true),
        (0x66, 0x71, Field::Number(6), Rm::Xmm, true),
        (0x66, 0x72, Field::Number(2), Rm::Xmm, true),
        (0x66, 0x72, Field::Number(4), Rm::Xmm, true),
        (0x66, 0x72, Field::Number(6), Rm::Xmm, true),
        (0x66, 0x73, Field::Number(2), Rm::Xmm, true),
        (0x66, 0x73, Field::Number(3), Rm::Xmm, true),
        (0x66, 0x73, Field::Number(6), Rm::Xmm, true),
        (0x66, 0x73, Field::Number(7), Rm::Xmm, true),
        (0, 0xAE, Field::Number(3), Rm::Mem, false),
        (0, 0x18, Field::Number(1), Rm::Mem, false),
    ];
    let Some((prefix, opcode, reg, rm, immediate)) = rng.pick(&FORMS) else { return };
    let reg = match reg {
        Field::Xmm => rng.byte() & 7,
        Field::Int => writable(rng),
        Field::Number(number) => number,
    };
    let other = rng.byte() & 7;
    let memory = match rm {
        Rm::Xmm => false,
        Rm::Any => rng.below(3) == 0,
        Rm::Mem => true,
    };
    if prefix != 0 {
        bytes.push(prefix);
    }
    bytes.extend([0x0F, opcode]);
    if memory {
        bytes.extend([0x43 | (reg << 3), rng.byte() & 0xFC]);
    } else {
        bytes.push(0xC0 | (reg << 3) | other);
    }
    if immediate {
        // シフトの量は欄の幅の前後が多い。
        bytes.push(if rng.below(2) == 0 { rng.byte() } else { rng.byte() % 40 });
    }
}
