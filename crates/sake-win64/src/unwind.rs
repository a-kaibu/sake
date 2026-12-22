//! スタックの巻き戻し: 止まった所の CPU の状態から、呼び出し元の状態 (呼び出しが戻った直後) を求める。
//!
//! x64 の関数は、始めに決まった形の命令でスタックを取りレジスタを退避し、その並びを `UNWIND_INFO` に書いておく。
//! 巻き戻しは、止まった位置までに行われた並びを後ろから取り消す。終わりの片付けの途中 (RSP を戻し始めた後) で
//! 止まったときは、並びではなく残りの命令を読んで先に進める。形の定めは Microsoft の文書 (x64 exception handling)。

mod epilogue;
mod info;

use sake_isa::Addr64;
use sake_x64::{Cpu, Reg};

use self::info::{Info, Operation};

/// 続きの情報 (chained) を辿る数の上限。輪になった表で止まらないことを防ぐ。
const CHAIN: usize = 32;
/// `RUNTIME_FUNCTION` の巻き戻しの情報の RVA のこのビットが立てば、RVA は別の `RUNTIME_FUNCTION` を指す。
const INDIRECT: u32 = 1;

/// 関数の表の一つの項目 (`RUNTIME_FUNCTION`)。どれもイメージの中の位置 (RVA)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Function {
    /// 関数の始まり。
    pub start: u32,
    /// 関数の終わりの次。
    pub end: u32,
    /// 巻き戻しの情報。
    pub unwind: u32,
}

impl Function {
    /// 表の一つの項目のバイト数。
    pub const BYTES: u32 = 12;

    /// 項目の 12 バイトを読む。
    ///
    /// # 契約
    /// - 後: 始まり・終わり・巻き戻しの情報の RVA (リトルエンディアン) @test(sake::pe_object pe_object::every_x64_function_is_found_by_each_of_its_addresses)
    ///
    /// 篩型で絞らない: バイトはどの値でも
    #[flux_rs::spec(fn([u8; 12]) -> Function)]
    #[must_use]
    pub const fn from_bytes(bytes: [u8; 12]) -> Function {
        let [a, b, c, d, e, f, g, h, i, j, k, l] = bytes;
        Function { start: u32::from_le_bytes([a, b, c, d]), end: u32::from_le_bytes([e, f, g, h]), unwind: u32::from_le_bytes([i, j, k, l]) }
    }
}

/// 巻き戻せなかった理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure<E> {
    /// メモリを読めなかった。
    Memory(E),
    /// 巻き戻しの情報が壊れている (知らない版か操作、途中で終わる並び、長すぎる続き)。
    Malformed,
}

/// 言語ごとのハンドラ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Handler {
    /// ハンドラの RVA。
    pub routine: u32,
    /// ハンドラへ渡す、言語ごとのデータの RVA。
    pub data: u32,
    /// 例外の配送で呼ぶ (`UNW_FLAG_EHANDLER`)。
    pub exception: bool,
    /// 巻き戻しで呼ぶ (`UNW_FLAG_UHANDLER`)。
    pub termination: bool,
}

/// 一段巻き戻した結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unwound {
    /// 呼び出し元の状態。
    pub caller: Cpu,
    /// 関数の枠の番地 (establisher frame)。
    pub frame: Addr64,
    /// ハンドラ。関数の始めと終わりの片付けの途中では、ハンドラは働かないので `None`。
    pub handler: Option<Handler>,
}

/// 巻き戻すプログラム: メモリの読み取りと、イメージの関数の表。
pub trait Guest<E> {
    /// メモリを読む。
    ///
    /// # 契約
    /// - 拒む: 読めなければ、使う側の理由
    /// - 後: `at` からの内容で `out` を満たす
    /// - 変える: self, out
    /// - 失敗: 変えうる self, out — 読めた所まで書く (呼ぶ側は捨てる)
    ///
    /// 篩型で絞らない: 番地はどの値でも (読めなければ Err で返す)
    #[flux_rs::spec(fn(&mut Self, Addr64, &mut [u8]) -> Result<(), E>)]
    fn load(&mut self, at: Addr64, out: &mut [u8]) -> Result<(), E>;

    /// 関数の表から探す。
    ///
    /// # 契約
    /// - 拒む: 無ければ `None`
    /// - 後: RVA `rva` を含む項目
    /// - 変える: self
    ///
    /// 篩型で絞らない: 位置はどの値でも (無ければ None)
    #[flux_rs::spec(fn(&mut Self, u32) -> Option<Function>)]
    fn function(&mut self, rva: u32) -> Option<Function>;
}

/// `at` の 8 バイト。
///
/// # 契約
/// - 拒む: 読めなければ `Memory`
/// - 後: `at` の 64 ビット (リトルエンディアン)
/// - 変える: guest
/// - 失敗: 変えうる guest — 読む側の控え (TLB など) だけで、メモリの中身は変えない
///
/// 篩型で絞らない: 番地はどの値でも (読むだけ)
#[flux_rs::spec(fn<E, G>(&mut G, u64) -> Result<u64, Failure<E>>)]
fn word<E, G: Guest<E>>(guest: &mut G, at: u64) -> Result<u64, Failure<E>> {
    let mut bytes = [0; 8];
    guest.load(Addr64::new(at), &mut bytes).map_err(Failure::Memory)?;
    Ok(u64::from_le_bytes(bytes))
}

/// スタックの頂の 8 バイトを降ろす。
///
/// # 契約
/// - 拒む: 読めなければ `Memory`
/// - 後: 降ろした値。RSP は 8 進む
/// - 変える: guest, cpu
/// - 失敗: 変えうる guest — 読む側の控え (TLB など) だけで、メモリの中身は変えない
///
/// 篩型で絞らない: 番地はどの値でも (2^64 で回る)
#[flux_rs::spec(fn<E, G>(&mut Cpu, &mut G) -> Result<u64, Failure<E>>)]
fn pop<E, G: Guest<E>>(cpu: &mut Cpu, guest: &mut G) -> Result<u64, Failure<E>> {
    let at = cpu.reg(Reg::Rsp);
    let value = word(guest, at)?;
    cpu.set_reg(Reg::Rsp, at.wrapping_add(8));
    Ok(value)
}

/// 関数の表に載らない関数 (葉: スタックもレジスタも変えない) の呼び出し元。
///
/// # 契約
/// - 拒む: 戻り先を読めなければ `Memory`
/// - 後: RSP の指す戻り先へ戻った状態 @test(sake-win64::unwind made::a_leaf_returns_to_the_top_of_the_stack)
/// - 変える: guest
/// - 失敗: 変えうる guest — 読む側の控え (TLB など) だけで、メモリの中身は変えない @test(sake-win64::unwind made::a_leaf_returns_to_the_top_of_the_stack)
///
/// 篩型で絞らない: 状態はどの値でも (読めなければ Err で返す)
#[flux_rs::spec(fn<E, G>(Cpu, &mut G) -> Result<Cpu, Failure<E>>)]
pub fn leaf<E, G: Guest<E>>(mut cpu: Cpu, guest: &mut G) -> Result<Cpu, Failure<E>> {
    cpu.rip = pop(&mut cpu, guest)?;
    Ok(cpu)
}

/// `base` に置いたイメージの関数 `function` の中 (RIP) で止まった `cpu` の、呼び出し元の状態。`guest` はそのプログラム。
///
/// # 契約
/// - 前: RIP は `function` の始まりから終わりの手前まで @caller
/// - 拒む: イメージかスタックを読めなければ `Memory`、巻き戻しの情報が壊れていれば `Malformed`
/// - 後: 呼び出しが戻った直後の状態 (保つ約束のレジスタ、RSP、RIP)、関数の枠、ハンドラ @test(sake-win64::unwind executed::every_point_of_a_function_unwinds_to_its_caller) @test(sake-win64::unwind made::the_handler_works_only_in_the_body)
/// - 変える: guest
/// - 失敗: 変えうる guest — 読む側の控え (TLB など) だけで、メモリの中身は変えない @test(sake-win64::unwind made::damaged_information_is_refused)
///
/// 篩型で絞らない: 番地はどの値でも (読めなければ Err で返す)
#[flux_rs::spec(fn<E, G>(Cpu, u64, Function, &mut G) -> Result<Unwound, Failure<E>>)]
pub fn unwind<E, G: Guest<E>>(mut cpu: Cpu, base: u64, function: Function, guest: &mut G) -> Result<Unwound, Failure<E>> {
    let function = direct(function, base, guest)?;
    let first = Info::read(base, function.unwind, guest)?;
    let offset = cpu.rip.wrapping_sub(base.wrapping_add(u64::from(function.start)));
    let prologue = offset < u64::from(first.prologue);
    let frame = first.frame_at(&cpu, prologue.then_some(offset));
    // 始めの途中から戻る関数もあるので、片付けの形は始めの中でも調べる。
    if let Some(caller) = epilogue::finish(&cpu, base, function, &first, guest)? {
        return Ok(Unwound { caller, frame: Addr64::new(frame), handler: None });
    }
    let mut info = first;
    // 始めの途中なら、止まった位置までに終えた操作だけを取り消す。続きの情報の操作は全て終えている。
    let mut done = prologue.then_some(offset);
    for _ in 0..CHAIN {
        let machine = undo(&mut cpu, &info, done, guest)?;
        done = None;
        let Some(next) = info.next else {
            if !machine {
                cpu.rip = pop(&mut cpu, guest)?;
            }
            return Ok(Unwound { caller: cpu, frame: Addr64::new(frame), handler: if prologue { None } else { info.handler } });
        };
        info = Info::read(base, direct(next, base, guest)?.unwind, guest)?;
    }
    Err(Failure::Malformed)
}

/// `function` が続きの部分なら、続く元を辿った本当の関数の項目。
///
/// # 契約
/// - 拒む: 情報を読めなければ `Memory`、壊れているか続きが長すぎれば `Malformed`
/// - 後: 続きの情報を持たない項目
/// - 変える: guest
/// - 失敗: 変えうる guest — 読む側の控え (TLB など) だけで、メモリの中身は変えない
///
/// 篩型で絞らない: 番地はどの値でも (読めなければ Err で返す)
#[flux_rs::spec(fn<E, G>(Function, u64, &mut G) -> Result<Function, Failure<E>>)]
fn primary<E, G: Guest<E>>(function: Function, base: u64, guest: &mut G) -> Result<Function, Failure<E>> {
    let mut whole = direct(function, base, guest)?;
    for _ in 0..CHAIN {
        match Info::read(base, whole.unwind, guest)?.next {
            Some(next) => whole = direct(next, base, guest)?,
            None => return Ok(whole),
        }
    }
    Err(Failure::Malformed)
}

/// 別の項目を指す項目なら、指す先の項目。
///
/// # 契約
/// - 拒む: 指す先を読めなければ `Memory`
/// - 後: `function` か、その指す先
/// - 変える: guest
/// - 失敗: 変えうる guest — 読む側の控え (TLB など) だけで、メモリの中身は変えない
///
/// 篩型で絞らない: 番地はどの値でも (読めなければ Err で返す)
#[flux_rs::spec(fn<E, G>(Function, u64, &mut G) -> Result<Function, Failure<E>>)]
fn direct<E, G: Guest<E>>(function: Function, base: u64, guest: &mut G) -> Result<Function, Failure<E>> {
    if function.unwind & INDIRECT == 0 {
        return Ok(function);
    }
    info::function(base.wrapping_add(u64::from(function.unwind & !INDIRECT)), guest)
}

/// `info` の操作のうち、`done` (`None` なら全て) までに終えたものを後ろから取り消す。割り込みの枠を降ろしたら真。
///
/// # 契約
/// - 拒む: スタックを読めなければ `Memory`
/// - 後: 操作の前の状態。割り込みの枠なら、RIP と RSP は割り込まれた所のもので真
/// - 変える: guest, cpu
/// - 失敗: 変えうる guest, cpu — 途中まで取り消して止まる (呼ぶ側は状態を捨てる)
///
/// 篩型で絞らない: 位置はどの値でも (比べるだけ)
#[flux_rs::spec(fn<E, G>(&mut Cpu, &Info, Option<u64>, &mut G) -> Result<bool, Failure<E>>)]
fn undo<E, G: Guest<E>>(cpu: &mut Cpu, info: &Info, done: Option<u64>, guest: &mut G) -> Result<bool, Failure<E>> {
    // 退避の位置は、スタックを取り終えた所から数える。
    let saved = info.frame_at(cpu, done);
    for step in &info.steps {
        if done.is_some_and(|offset| u64::from(step.end) > offset) {
            continue;
        }
        match step.operation {
            Operation::Push(reg) => {
                let value = pop(cpu, guest)?;
                cpu.set_reg(reg, value);
            }
            Operation::Allocate(size) => cpu.set_reg(Reg::Rsp, cpu.reg(Reg::Rsp).wrapping_add(size)),
            Operation::SetFrame => cpu.set_reg(Reg::Rsp, saved),
            Operation::Save(reg, at) => cpu.set_reg(reg, word(guest, saved.wrapping_add(at))?),
            Operation::SaveVector(reg, at) => {
                let mut bytes = [0; 16];
                guest.load(Addr64::new(saved.wrapping_add(at)), &mut bytes).map_err(Failure::Memory)?;
                cpu.set_xmm(reg, u128::from_le_bytes(bytes));
            }
            Operation::Epilogue => {}
            Operation::MachineFrame { error } => {
                let at = cpu.reg(Reg::Rsp).wrapping_add(if error { 8 } else { 0 });
                cpu.rip = word(guest, at)?;
                cpu.set_reg(Reg::Rsp, word(guest, at.wrapping_add(24))?);
                return Ok(true);
            }
        }
    }
    Ok(false)
}
