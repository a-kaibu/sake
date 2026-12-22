//! 巻き戻しの情報 (`UNWIND_INFO`) の読み取り。
//!
//! 頭は 4 バイト: 版 (下 3 ビット) と印、始めの長さ、操作の並びの長さ、枠のレジスタとその位置。操作は 2 バイトの欄の
//! 並びで、関数が行ったのと逆の順に並ぶ。並びは偶数の欄に揃え、その後ろに続きの項目かハンドラがある。

use sake_isa::Addr64;
use sake_x64::{Cpu, Reg, XmmReg};

use super::{Failure, Function, Guest, Handler};

/// 例外の配送で呼ぶハンドラがある。
const EXCEPTION: u8 = 1;
/// 巻き戻しで呼ぶハンドラがある。
const TERMINATION: u8 = 2;
/// 続きの情報がある。
const CHAINED: u8 = 4;

/// 始めの命令が行う一つの操作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Operation {
    /// レジスタを積む。
    Push(Reg),
    /// スタックを取る。
    Allocate(u64),
    /// 枠のレジスタを RSP から決める。
    SetFrame,
    /// レジスタを、取ったスタックの位置に書く。
    Save(Reg, u64),
    /// XMM レジスタを、取ったスタックの位置に書く。
    SaveVector(XmmReg, u64),
    /// 終わりの片付けの位置 (版 2)。片付けの途中かは命令を読んで決めるので、値は使わない。
    Epilogue,
    /// CPU が例外で積む枠 (`error` なら誤りの番号も)。
    MachineFrame { error: bool },
}

/// 操作と、それを終えた位置 (関数の始まりから)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Step {
    pub(super) end: u8,
    pub(super) operation: Operation,
}

/// 巻き戻しの情報。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Info {
    /// 始めの長さ。
    pub(super) prologue: u8,
    /// 枠のレジスタと、決めたときの RSP からの距離。
    pub(super) register: Option<(Reg, u64)>,
    /// 操作 (行ったのと逆の順)。
    pub(super) steps: Vec<Step>,
    /// 続きの項目。
    pub(super) next: Option<Function>,
    /// ハンドラ。
    pub(super) handler: Option<Handler>,
}

impl Info {
    /// `base` に置いたイメージの RVA `rva` の情報。
    ///
    /// # 契約
    /// - 拒む: 読めなければ `Memory`、知らない版か操作、途中で終わる操作なら `Malformed`
    /// - 後: 操作の並び、枠のレジスタ、続きの項目かハンドラ
    /// - 変える: guest
    /// - 失敗: 変えうる guest — 読む側の控え (TLB など) だけで、メモリの中身は変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (読めなければ Err で返す)
    #[flux_rs::spec(fn<E, G>(u64, u32, &mut G) -> Result<Info, Failure<E>>)]
    pub(super) fn read<E, G: Guest<E>>(base: u64, rva: u32, guest: &mut G) -> Result<Info, Failure<E>> {
        let at = base.wrapping_add(u64::from(rva));
        let mut head = [0; 4];
        guest.load(Addr64::new(at), &mut head).map_err(Failure::Memory)?;
        let [version, prologue, count, register] = head;
        if !matches!(version & 7, 1 | 2) {
            return Err(Failure::Malformed);
        }
        let flags = version >> 3;
        let mut bytes = vec![0; usize::from(count).saturating_mul(2)];
        guest.load(Addr64::new(at.wrapping_add(4)), &mut bytes).map_err(Failure::Memory)?;
        let steps = operations(&bytes, version & 7 == 2).ok_or(Failure::Malformed)?;
        // 並びは偶数の欄に揃える。
        let after = u32::from(count).next_multiple_of(2).wrapping_mul(2).wrapping_add(4);
        let tail = at.wrapping_add(u64::from(after));
        let next = if flags & CHAINED != 0 { Some(function(tail, guest)?) } else { None };
        let handler = if flags & CHAINED == 0 && flags & (EXCEPTION | TERMINATION) != 0 {
            let mut routine = [0; 4];
            guest.load(Addr64::new(tail), &mut routine).map_err(Failure::Memory)?;
            Some(Handler { routine: u32::from_le_bytes(routine), data: rva.wrapping_add(after).wrapping_add(4), exception: flags & EXCEPTION != 0, termination: flags & TERMINATION != 0 })
        } else {
            None
        };
        let register = (register & 15 != 0).then(|| (Reg::from_bits(register), u64::from(register >> 4).wrapping_mul(16)));
        Ok(Info { prologue, register, steps, next, handler })
    }

    /// 取り終えたスタックの下の番地。`done` は始めの途中で止まった位置 (`None` なら始めを終えている)。
    ///
    /// # 契約
    /// - 後: 枠のレジスタを決め終えていればそこから求めた番地、そうでなければ RSP
    ///
    /// 篩型で絞らない: 番地はどの値でも (2^64 で回る)
    #[flux_rs::spec(fn(&Self, &Cpu, Option<u64>) -> u64)]
    pub(super) fn frame_at(&self, cpu: &Cpu, done: Option<u64>) -> u64 {
        let set = match done {
            None => true,
            Some(offset) => self.steps.iter().any(|step| step.operation == Operation::SetFrame && u64::from(step.end) <= offset),
        };
        match self.register {
            Some((reg, distance)) if set => cpu.reg(reg).wrapping_sub(distance),
            Some(_) | None => cpu.reg(Reg::Rsp),
        }
    }
}

/// 番地 `at` の `RUNTIME_FUNCTION`。
///
/// # 契約
/// - 拒む: 読めなければ `Memory`
/// - 後: 始まり・終わり・巻き戻しの情報の RVA
/// - 変える: guest
/// - 失敗: 変えうる guest — 読む側の控え (TLB など) だけで、メモリの中身は変えない
///
/// 篩型で絞らない: 番地はどの値でも (読めなければ Err で返す)
#[flux_rs::spec(fn<E, G>(u64, &mut G) -> Result<Function, Failure<E>>)]
pub(super) fn function<E, G: Guest<E>>(at: u64, guest: &mut G) -> Result<Function, Failure<E>> {
    let mut bytes = [0; 12];
    guest.load(Addr64::new(at), &mut bytes).map_err(Failure::Memory)?;
    Ok(Function::from_bytes(bytes))
}

/// 2 バイトの欄の並び `bytes` の操作。`epilogues` なら版 2 で、番号 6 は片付けの位置。
///
/// # 契約
/// - 拒む: 知らない操作か、途中で終わる操作があれば `None`
/// - 後: 並んだ順の操作
///
/// 篩型で絞らない: 切れ端はどの長さでも (足りなければ None)
#[flux_rs::spec(fn(&[u8], bool) -> Option<Vec<Step>>)]
fn operations(bytes: &[u8], epilogues: bool) -> Option<Vec<Step>> {
    let mut slots = bytes.as_chunks::<2>().0.iter().map(|[low, high]| (*low, *high));
    let mut steps = Vec::new();
    while let Some((end, packed)) = slots.next() {
        let number = packed >> 4;
        let mut half = || slots.next().map(|(low, high)| u64::from(u16::from_le_bytes([low, high])));
        let operation = match packed & 15 {
            0 => Operation::Push(Reg::from_bits(number)),
            1 if number == 0 => Operation::Allocate(half()?.wrapping_mul(8)),
            1 if number == 1 => Operation::Allocate(half()? | half()? << 16),
            2 => Operation::Allocate(u64::from(number).wrapping_mul(8).wrapping_add(8)),
            3 => Operation::SetFrame,
            4 => Operation::Save(Reg::from_bits(number), half()?.wrapping_mul(8)),
            5 => Operation::Save(Reg::from_bits(number), half()? | half()? << 16),
            6 if epilogues => Operation::Epilogue,
            8 => Operation::SaveVector(XmmReg::from_bits(number), half()?.wrapping_mul(16)),
            9 => Operation::SaveVector(XmmReg::from_bits(number), half()? | half()? << 16),
            10 if number < 2 => Operation::MachineFrame { error: number == 1 },
            _ => return None,
        };
        steps.push(Step { end, operation });
    }
    Some(steps)
}
