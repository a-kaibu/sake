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
    const FORMS: [(u8, u8, bool, bool, bool); 73] = [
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
        (0, 0x2E, false, false, false),
        (0, 0x2F, false, false, false),
        (0x66, 0x2E, false, false, false),
        (0x66, 0x2F, false, false, false),
    ];
    let mut bytes = Vec::new();
    for _ in 0..count {
        if rng.below(4) == 0 {
            sse_selected(rng, &mut bytes);
            continue;
        }
        if rng.below(12) == 0 {
            sse_shifted(rng, &mut bytes);
            continue;
        }
        if rng.below(5) == 0 {
            sse_vector(rng, &mut bytes);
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

/// 欄ごとの整数の演算・並べ替えと詰め込みの命令の 2 バイト目の全て (接頭辞は 66、PAND・POR などビットごとの演算とシフトを除く)。
pub const SSE_INTEGER: [u8; 45] = [
    0x60, 0x61, 0x62, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69, 0x6A, 0x6B, 0x6C, 0x6D, 0x74, 0x75, 0x76, 0xD4, 0xD5, 0xD8, 0xD9, 0xDA, 0xDC, 0xDD, 0xDE, 0xE0, 0xE3, 0xE4, 0xE5, 0xE8, 0xE9, 0xEA,
    0xEC, 0xED, 0xEE, 0xF4, 0xF5, 0xF6, 0xF8, 0xF9, 0xFA, 0xFB, 0xFC, 0xFD, 0xFE,
];

/// 二つの XMM の間の変換の命令の全て (接頭辞 (0 は無し)、2 バイト目)。
pub const SSE_CONVERSIONS: [(u8, u8); 10] = [(0, 0x5A), (0x66, 0x5A), (0xF3, 0x5A), (0xF2, 0x5A), (0, 0x5B), (0x66, 0x5B), (0xF3, 0x5B), (0xF3, 0xE6), (0x66, 0xE6), (0xF2, 0xE6)];

/// 欄ごとの整数の演算・並べ替え・詰め込みか、二つの XMM の間の変換を一つ `bytes` へ足す。
///
/// # 契約
/// - 後: 一つの命令の符号を `bytes` の末尾へ足す。メモリのオペランドは \[EBX + disp8\]
/// - 変える: rng, bytes
fn sse_vector(rng: &mut Rng, bytes: &mut Vec<u8>) {
    let (prefix, opcode) = if rng.below(4) == 0 {
        rng.pick(&SSE_CONVERSIONS).unwrap_or(SSE_CONVERSIONS[0])
    } else {
        (0x66, rng.pick(&SSE_INTEGER).unwrap_or(SSE_INTEGER[0]))
    };
    if prefix != 0 {
        bytes.push(prefix);
    }
    let (dst, src) = (rng.byte() & 7, rng.byte() & 7);
    bytes.extend([0x0F, opcode]);
    if rng.below(3) == 0 {
        // 16 の倍数の変位が多い (16 バイトのオペランドは揃っていなければ #GP)。
        let disp = if rng.below(4) == 0 { rng.byte() } else { rng.byte() & 0xF0 };
        bytes.extend([0x43 | (dst << 3), disp]);
    } else {
        bytes.push(0xC0 | (dst << 3) | src);
    }
}

/// XMM かメモリの量だけずらす命令 (PSRLW・PSRLD・PSRLQ・PSRAW・PSRAD・PSLLW・PSLLD・PSLLQ) を `bytes` へ足す。量を XMM から
/// 読むなら、半分は先に PSRLQ で量を小さくする (無作為な 64 ビットの量は、ほとんどが欄の幅より大きい)。
///
/// # 契約
/// - 後: 一つか二つの命令の符号を `bytes` の末尾へ足す。メモリのオペランドは \[EBX + disp8\]
/// - 変える: rng, bytes
fn sse_shifted(rng: &mut Rng, bytes: &mut Vec<u8>) {
    let Some(opcode) = rng.pick(&[0xD1u8, 0xD2, 0xD3, 0xE1, 0xE2, 0xF1, 0xF2, 0xF3]) else { return };
    let (reg, count) = (rng.byte() & 7, rng.byte() & 7);
    if rng.below(4) == 0 {
        bytes.extend([0x66, 0x0F, opcode, 0x43 | (reg << 3), rng.byte() & 0xF0]);
        return;
    }
    if rng.below(2) == 0 {
        // psrlq count, 57..=60: 量は 0 から 127 の中。
        bytes.extend([0x66, 0x0F, 0x73, 0xD0 | count, 0x39 | (rng.byte() & 3)]);
    }
    bytes.extend([0x66, 0x0F, opcode, 0xC0 | (reg << 3) | count]);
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
    const FORMS: [(u8, u8, Field, Rm, bool); 26] = [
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
        (0, 0xC2, Field::Xmm, Rm::Any, true),
        (0x66, 0xC2, Field::Xmm, Rm::Any, true),
        (0xF3, 0xC2, Field::Xmm, Rm::Any, true),
        (0xF2, 0xC2, Field::Xmm, Rm::Any, true),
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
