//! 分岐のある命令の列を作る。

use sake_cpu::Reg;
use sake_cpu::exec::Gate;
use sake_harness::{entry, mmx_program, sse_program, x87_program};
use crate::harness::{CODE, Case, DATA, Ram, Rng};

/// 分岐の行き先。
#[derive(Clone, Copy, Debug)]
pub(super) enum Jump {
    /// 条件 `cond` なら `to` 番目の列へ、でなければ次の列へ。
    If { cond: u8, to: usize },
    /// `to` 番目の列へ。
    Always(usize),
    /// 次の列へ続く。
    None,
}

/// 0 から `most` − 1 の無作為な数。
pub(super) fn below(rng: &mut Rng, most: usize) -> usize {
    usize::try_from(rng.below(u64::try_from(most).unwrap())).unwrap()
}

/// `base` から `offset` バイト先の番地。
pub(super) fn address(base: u32, offset: usize) -> u32 {
    base.wrapping_add(u32::try_from(offset).unwrap())
}

/// 列ごとの命令と分岐を続けて置いたコード (分岐は全て rel32)。最後は HLT。
pub(super) fn assemble(parts: &[(Vec<u8>, Jump)]) -> Vec<u8> {
    let size = |jump: Jump| match jump {
        Jump::If { .. } => 6usize,
        Jump::Always(_) => 5,
        Jump::None => 0,
    };
    let mut at = vec![0usize];
    for (bytes, jump) in parts {
        at.push([bytes.len(), size(*jump)].iter().sum::<usize>().wrapping_add(*at.last().unwrap()));
    }
    let mut code = Vec::new();
    for (bytes, jump) in parts {
        code.extend(bytes);
        let end = code.len().wrapping_add(size(*jump));
        let to = |to: usize| i32::try_from(at[to]).unwrap().wrapping_sub(i32::try_from(end).unwrap()).to_le_bytes();
        match *jump {
            Jump::If { cond, to: target } => {
                code.extend([0x0F, 0x80 | (cond & 15)]);
                code.extend(to(target));
            }
            Jump::Always(target) => {
                code.push(0xE9);
                code.extend(to(target));
            }
            Jump::None => {}
        }
    }
    code.push(0xF4);
    code
}

/// フラグとレジスタを行き来させる短い整数の命令。フラグを残すもの・一部だけ変えるもの・全て変えるもの・読むもの、読み書き・
/// 文字列命令を含む。番地は EBX (データの領域)・ESI・EDI。
pub(super) const SHORT: [&[u8]; 28] = [
    &[0x40],
    &[0x49],
    &[0x01, 0xC8],
    &[0x29, 0xCA],
    &[0x39, 0xD0],
    &[0x85, 0xC9],
    &[0x31, 0xD2],
    &[0x83, 0xC0, 0x7F],
    &[0x11, 0xC8],
    &[0x19, 0xD1],
    &[0x8B, 0xC1],
    &[0x92],
    &[0x87, 0xCA],
    &[0x0F, 0x94, 0xC1],
    &[0x0F, 0x4C, 0xC2],
    &[0x9F],
    &[0x9E],
    &[0xF9],
    &[0xF5],
    &[0xFC],
    &[0xFD],
    &[0x8B, 0x43, 0x08],
    &[0x89, 0x43, 0x0C],
    &[0xFF, 0x43, 0x10],
    &[0x0F, 0xB6, 0x4B, 0x03],
    &[0xAC],
    &[0xAA],
    &[0xD1, 0xE8],
];

/// 種 `seed` の、2 から 9 の列を分岐でつないだ場合。分岐は多くが前へ、残りが先頭へ、ときどきどこへでも (内側の周・自分)。
pub(super) fn branchy(seed: u64, rewrite: bool) -> Case {
    let mut rng = Rng::new(seed);
    let mut ram = Ram::new(rewrite);
    let count = below(&mut rng, 8).wrapping_add(2);
    // 列ごとの命令の種類: 整数だけの場合を半分にし、残りに SSE・x87・MMX を混ぜる。
    let kinds = if rng.chance() { 1 } else { 4 };
    let mut parts = Vec::new();
    for index in 0..count {
        let bytes = match rng.below(kinds) {
            0 => (0..rng.below(5)).flat_map(|_| rng.pick(&SHORT).unwrap().to_vec()).collect(),
            1 => sse_program(&mut rng, 3),
            2 => x87_program(&mut rng, 3),
            _ => mmx_program(&mut rng, 2),
        };
        let to = match rng.below(8) {
            0..=4 => below(&mut rng, 3).wrapping_add(index).wrapping_add(1).min(count),
            5 | 6 => 0,
            _ => below(&mut rng, count.wrapping_add(1)),
        };
        let jump = match rng.below(8) {
            0 => Jump::None,
            1 => Jump::Always(to),
            _ => Jump::If { cond: rng.byte(), to },
        };
        // 最後の列は先頭へ戻る (HLT へ落ちることもある)。
        parts.push((bytes, if index.wrapping_add(1) == count { Jump::If { cond: rng.byte(), to: 0 } } else { jump }));
    }
    let code = assemble(&parts);
    let mut cpu = if kinds == 1 { entry(&mut rng, false, false) } else { sake_harness::x87_entry(&mut rng, &mut ram, &code) };
    ram.bytes[..code.len()].copy_from_slice(&code);
    if kinds == 1 {
        let near = |rng: &mut Rng| address(DATA, below(rng, 0x200).wrapping_add(0x100));
        for reg in [Reg::Ebx, Reg::Esi, Reg::Edi] {
            // ときどきそのまま (読めない番地で失敗する)。
            if rng.below(8) != 0 {
                cpu.set_reg(reg, near(&mut rng));
            }
        }
        if rewrite {
            cpu.set_reg(Reg::Edi, address(CODE, below(&mut rng, code.len())));
        }
    }
    let gate = (rng.below(8) == 0).then(|| {
        let at = address(CODE, below(&mut rng, code.len()));
        Gate { first: at, last: at }
    });
    let first = sake_cpu::decode::decode(&code, CODE).map(|inst| inst.op).unwrap();
    Case { ram, cpu, gate, budget: rng.below(300).wrapping_add(1), first }
}
