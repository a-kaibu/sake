//! 関数の終わりの片付けの途中で止まったときの巻き戻し。
//!
//! 片付けの形は決まっている: RSP を戻す命令 (`add rsp, 数` か `lea rsp, [枠のレジスタ + 数]`) が高々一つ、8 バイトの
//! `pop` がいくつか、最後に `ret` か、別の関数へ移る `jmp`。止まった所から後ろがこの形なら、残りの命令を行えば呼び出し元に着く。

use sake_isa::Addr64;
use sake_x64::{Cpu, Reg};

use super::info::Info;
use super::{Failure, Function, Guest, pop, primary};

/// 命令を読む幅。片付けの一つの命令はこれより短い。
const WINDOW: usize = 8;
/// `pop` の数の上限 (汎用レジスタの数)。
const POPS: usize = 16;

/// 止まった所から後ろが片付けの形なら、残りを行った呼び出し元の状態。
///
/// # 契約
/// - 拒む: 命令かスタックを読めなければ `Memory`
/// - 後: 片付けの形なら、残りの命令を行って戻った状態。違う形なら `None`
/// - 変える: guest
/// - 失敗: 変えうる guest — 読む側の控え (TLB など) だけで、メモリの中身は変えない
///
/// 篩型で絞らない: 番地はどの値でも (読めなければ Err で返す)
#[flux_rs::spec(fn<E, G>(&Cpu, u64, Function, &Info, &mut G) -> Result<Option<Cpu>, Failure<E>>)]
pub(super) fn finish<E, G: Guest<E>>(cpu: &Cpu, base: u64, function: Function, info: &Info, guest: &mut G) -> Result<Option<Cpu>, Failure<E>> {
    let mut code = Code { base, function, at: cpu.rip };
    let mut frame = None;
    if let Some((moved, len)) = release(cpu, info, code.window(guest)?) {
        frame = Some(moved);
        code.at = code.at.wrapping_add(len);
    }
    // 形が片付けだと決まるまで、スタックは読まない。
    let mut pops = Vec::new();
    for _ in 0..=POPS {
        let window = code.window(guest)?;
        if code.leaves(window, guest)? {
            let mut caller = *cpu;
            if let Some(rsp) = frame {
                caller.set_reg(Reg::Rsp, rsp);
            }
            for reg in pops {
                let value = pop(&mut caller, guest)?;
                caller.set_reg(reg, value);
            }
            caller.rip = pop(&mut caller, guest)?;
            return Ok(Some(caller));
        }
        let Some((reg, len)) = popped(window) else { return Ok(None) };
        pops.push(reg);
        code.at = code.at.wrapping_add(len);
    }
    Ok(None)
}

/// 読んでいる命令の並び。
struct Code {
    /// イメージの番地。
    base: u64,
    /// 関数の表の項目。
    function: Function,
    /// 次の命令。
    at: u64,
}

impl Code {
    /// 次の命令からの 8 バイト。片付けは関数の別の部分へ続くことがあるので、項目の終わりでは止めない。
    ///
    /// # 契約
    /// - 拒む: 次の命令の始めのバイトを読めなければ `Memory`
    /// - 後: 読めた所までのバイトと、残りの 0 (読めない所に掛かる命令は、実行もできない)
    /// - 変える: guest
    /// - 失敗: 変えうる guest — 読む側の控え (TLB など) だけで、メモリの中身は変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (読めなければ Err で返す)
    #[flux_rs::spec(fn<E, G>(&Self, &mut G) -> Result<[u8; _], Failure<E>>)]
    fn window<E, G: Guest<E>>(&self, guest: &mut G) -> Result<[u8; WINDOW], Failure<E>> {
        let mut window = [0; WINDOW];
        for (at, byte) in (0u64..).zip(window.as_chunks_mut::<1>().0) {
            match guest.load(Addr64::new(self.at.wrapping_add(at)), byte) {
                Ok(()) => {}
                Err(fault) if at == 0 => return Err(Failure::Memory(fault)),
                Err(_) => break,
            }
        }
        Ok(window)
    }

    /// `window` の命令が、関数から出る `ret` か `jmp` か。
    ///
    /// # 契約
    /// - 拒む: 直接の `jmp` の先の表と情報を読めなければ `Memory`、壊れていれば `Malformed`
    /// - 後: `ret`、別の関数か自分の始まりへの直接の `jmp`、番地を固定のメモリから読む `jmp`、REX.W の付いた間接の `jmp` なら真
    /// - 変える: guest
    /// - 失敗: 変えうる guest — 読む側の控え (TLB など) だけで、メモリの中身は変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (2^64 で回る)
    #[flux_rs::spec(fn<E, G>(&Self, [u8; _], &mut G) -> Result<bool, Failure<E>>)]
    fn leaves<E, G: Guest<E>>(&self, window: [u8; WINDOW], guest: &mut G) -> Result<bool, Failure<E>> {
        match window {
            [0xC3 | 0xC2, ..] | [0xF3, 0xC3, ..] | [0xFF, 0x25, ..] => Ok(true),
            [0xEB, distance, ..] => self.outside(2, i64::from(distance.cast_signed()), guest),
            [0xE9, a, b, c, d, ..] => self.outside(5, i64::from(i32::from_le_bytes([a, b, c, d])), guest),
            [rex, 0xFF, mode, ..] => Ok(rex & 0xF8 == 0x48 && mode & 0x38 == 0x20),
            _ => Ok(false),
        }
    }

    /// 長さ `len`、距離 `distance` の直接の `jmp` が、関数から出るか。関数は続きの部分に分かれていてもよい。
    ///
    /// # 契約
    /// - 拒む: 先の表と情報を読めなければ `Memory`、壊れていれば `Malformed`
    /// - 後: 別の関数か、本当の関数の始まり (自分を呼び直す) へなら真
    /// - 変える: guest
    /// - 失敗: 変えうる guest — 読む側の控え (TLB など) だけで、メモリの中身は変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (2^64 で回る)
    #[flux_rs::spec(fn<E, G>(&Self, u64, i64, &mut G) -> Result<bool, Failure<E>>)]
    fn outside<E, G: Guest<E>>(&self, len: u64, distance: i64, guest: &mut G) -> Result<bool, Failure<E>> {
        let target = self.at.wrapping_add(len).wrapping_add_signed(distance).wrapping_sub(self.base);
        let Ok(target) = u32::try_from(target) else { return Ok(true) };
        let Some(other) = guest.function(target) else { return Ok(true) };
        let whole = primary(other, self.base, guest)?;
        Ok(whole != primary(self.function, self.base, guest)? || target == whole.start)
    }
}

/// `window` が RSP を戻す命令なら、戻した RSP と命令の長さ。
///
/// # 契約
/// - 拒む: 違う命令なら `None`
/// - 後: `add rsp, 数` か、枠のレジスタからの `lea rsp, [レジスタ + 数]` なら、行った後の RSP と長さ。
///
/// 篩型で絞らない: 番地はどの値でも (2^64 で回る)
#[flux_rs::spec(fn(&Cpu, &Info, [u8; _]) -> Option<(u64, u64)>)]
fn release(cpu: &Cpu, info: &Info, window: [u8; WINDOW]) -> Option<(u64, u64)> {
    let near = |byte: u8| i64::from(byte.cast_signed());
    let far = |bytes: [u8; 4]| i64::from(i32::from_le_bytes(bytes));
    match window {
        [0x48, 0x83, 0xC4, a, ..] => Some((cpu.reg(Reg::Rsp).wrapping_add_signed(near(a)), 4)),
        [0x48, 0x81, 0xC4, a, b, c, d, _] => Some((cpu.reg(Reg::Rsp).wrapping_add_signed(far([a, b, c, d])), 7)),
        [rex, 0x8D, mode, a, b, c, d, e] if rex & 0xFE == 0x48 && mode & 0x38 == 0x20 => {
            let (register, _) = info.register?;
            let base = Reg::from_bits((rex & 1) << 3 | mode & 7);
            if base != register {
                return None;
            }
            // R12 を基底にする形だけは、SIB の一バイトが要る。
            let indexed = mode & 7 == 4;
            if indexed && a != 0x24 {
                return None;
            }
            let (distance, len) = match (mode >> 6, indexed) {
                (0, false) => (0, 3),
                (0, true) => (0, 4),
                (1, false) => (near(a), 4),
                (1, true) => (near(b), 5),
                (2, false) => (far([a, b, c, d]), 7),
                (2, true) => (far([b, c, d, e]), 8),
                _ => return None,
            };
            Some((cpu.reg(base).wrapping_add_signed(distance), len))
        }
        _ => None,
    }
}

/// `window` が 8 バイトの `pop` なら、レジスタと命令の長さ。
///
/// # 契約
/// - 拒む: 違う命令なら `None`
/// - 後: `pop` のレジスタと長さ。
#[flux_rs::spec(fn([u8; _]) -> Option<(Reg, u64)>)]
const fn popped(window: [u8; WINDOW]) -> Option<(Reg, u64)> {
    match window {
        [code, ..] if code & 0xF8 == 0x58 => Some((Reg::from_bits(code & 7), 1)),
        [rex, code, ..] if rex & 0xF0 == 0x40 && code & 0xF8 == 0x58 => Some((Reg::from_bits((rex & 1) << 3 | code & 7), 2)),
        _ => None,
    }
}
