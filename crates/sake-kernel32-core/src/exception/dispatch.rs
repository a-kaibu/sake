//! 例外の配送 (KiUserExceptionDispatcher と RtlDispatchException): 連なりの登録を内側から確かめて
//! ハンドラを呼び、その答えで続けるか、次へ進むか、プロセスを終える。底の登録は [`super::bottom`]。

use sake_cpu::{Flags, Reg};
use sake_mem::guest::Va;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::exception::{Exception, Touch, Violation, violation};
use sake_winapi::guest::OrFault as _;
use sake_winapi::step::Halt;

use super::answers::{Nested, Next, after_exception};
use super::block::{BLOCK_BYTES, BLOCK_CALL, BLOCK_DISPATCHER, BLOCK_FRAME, Block, Kind, Stage};
use super::context::{CONTEXT_BYTES, decode, encode};
use super::record::{EXCEPTION_NONCONTINUABLE, EXCEPTION_STACK_INVALID, ExceptionRecord, RECORD_BYTES};
use super::thread::{Delivering, NO_HANDLER, Outcome, Registration, Stack, exception_list, guest, placed, set_exception_list, surely};
use crate::thread::frames::{Arguments, Clear, Frames, Sizes};

/// ESP の下に置く三つ (CONTEXT、記録、配送の状態) の大きさ。
pub(super) const SIZES: Sizes = Sizes { context: CONTEXT_BYTES, record: RECORD_BYTES, block: BLOCK_BYTES };

/// ゲストのスタックに置いた一つの配送。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Delivery {
    /// 配送の状態を置いた番地。
    pub(super) at: u32,
    /// 配送の状態。
    pub(super) block: Block,
    /// [`Block::record`] の例外の記録。
    pub(super) record: ExceptionRecord,
}

/// 例外 `exception` を、スレッドの今の状態から配る。
///
/// # 契約
/// - 後: 例外のアドレスを EIP にした CONTEXT と記録を ESP の下に置いて、ベクタ化されたハンドラと連なりへ配る @test(sake::guests seh::the_default_host_matches_windows) @test(a_delivery_calls_what_the_chain_holds)
///
/// # Errors
///
/// スレッドの状態かスレッド環境に触れない内部の障害。
pub fn raise(state: &mut dyn Delivering, exception: Exception) -> Result<Outcome, Halt> {
    let cpu = *state.cpu()?;
    begin(state, (Kind::Exception, cpu.reg(Reg::Esp)), ExceptionRecord::of(exception), &encode(&cpu, exception.eip))
}

/// スタックの `sp` の下へ CONTEXT `context` と記録 `record` と配送の状態を置き、種類 `kind` の配送を始める。`sp` は配送の状態の [`Block::origin`] にも残す。
///
/// # 契約
/// - 後: `sp` の下の 4 バイトの境に CONTEXT、その下に記録と配送の状態を置いてベクタ化されたハンドラから配る。置けなければ (スタックが尽きた) プロセスを例外の番号で終える @test(sake::guests seh::the_default_host_matches_windows) @test(a_delivery_calls_what_the_chain_holds)
pub(super) fn begin(state: &mut dyn Delivering, (kind, sp): (Kind, u32), record: ExceptionRecord, context: &[u8; 716]) -> Result<Outcome, Halt> {
    let Frames { context: ctx, record: rec, block: at } = SIZES.below(sp);
    let mut block = Block::new(kind, rec, ctx, 0);
    block.origin = sp;
    if !placed(state, &[(ctx, context.as_slice()), (rec, &record.bytes()), (at, &block.bytes(at))])? {
        return Ok(Outcome::End(record.exception()));
    }
    Delivery { at, block, record }.vectored_after(state, None)
}

/// `context` の CONTEXT でスレッドを続ける (NtContinue)。読めなければアクセス違反で終える。拡張の部分の
/// MXCSR に予約のビットが立っていれば、その CONTEXT のまま、アドレス 0xFFFFFFFF の読みのアクセス違反を
/// 配る (例外のアドレスは CONTEXT の EIP でなく、配送の境界の入口。guest/sse.golden の xm.resume_reserved)。
///
/// # 契約
/// - 後: CONTEXT の ContextFlags の部分をスレッドへ読み戻して続ける。読めなければプロセスを STATUS_ACCESS_VIOLATION で終える。MXCSR の予約のビットが立っていれば、同じ CONTEXT でアクセス違反を配る @test(sake::guests seh::the_default_host_matches_windows) @test(sake::guests sse::the_default_host_matches_windows)
pub(super) fn continue_from(state: &mut dyn Delivering, context: u32) -> Result<Outcome, Halt> {
    let read = guest(state).read::<716>(Va::new(context)).or_fault()?;
    let Ok(bytes) = read else {
        return Ok(Outcome::End(violation(context, Violation { addr: context, access: Touch::Read })));
    };
    let gate = state.gates().returned;
    let cpu = state.cpu()?;
    if decode(cpu, &bytes).is_none() {
        let sp = cpu.reg(Reg::Esp);
        let refused = violation(gate, Violation { addr: u32::MAX, access: Touch::Read });
        return begin(state, (Kind::Exception, sp), ExceptionRecord::of(refused), &bytes);
    }
    Ok(Outcome::Run)
}

impl Delivery {
    /// 配送の記録のフラグと状態を書き戻す。記録の他の欄は書かない (Windows 実機も配る間に書き換えるのはフラグだけ。
    /// 渡された記録が読めて書けない所なら、書き足す前に access violation にしてある)。
    pub(super) fn save(&self, state: &mut dyn Delivering) -> Result<(), Halt> {
        let pieces: [(u32, &[u8]); 2] = [(self.block.record.wrapping_add(4), &self.record.flags.to_le_bytes()), (self.at, &self.block.bytes(self.at))];
        if placed(state, &pieces)? { Ok(()) } else { Err(super::thread::broken("配送の状態へ書けない")) }
    }

    /// プロセスをこの例外の番号で終える。
    pub(super) const fn ended(&self) -> Outcome {
        Outcome::End(self.record.exception())
    }

    /// ベクタ化された例外のハンドラがどれも処理しなかった: 連なりの先頭 (FS:[0]) から配る。
    pub(super) fn search_chain(self, state: &mut dyn Delivering) -> Result<Outcome, Halt> {
        let head = exception_list(state)?;
        self.search(state, head)
    }

    /// 登録 `start` から連なりを探す。入れ子の登録はその場で答え、他の登録はハンドラを呼ぶ。
    ///
    /// # 契約
    /// - 後: 連なりの終わり、スタックの外の登録、または呼べないハンドラなら (底に届かない) プロセスを例外の番号で終える。底の登録は底の扱い、入れ子の登録はその答えで進み、他はそのハンドラを呼ぶ @test(sake::guests seh::the_default_host_matches_windows) @test(sake::guests sehunhandled::the_default_host_matches_windows) @test(a_delivery_calls_what_the_chain_holds)
    fn search(mut self, state: &mut dyn Delivering, start: u32) -> Result<Outcome, Halt> {
        let stack = Stack::of(state)?;
        let gates = state.gates();
        let mut reg = start;
        loop {
            if reg == NO_HANDLER {
                return Ok(self.ended());
            }
            let Some(Registration { next, handler, establisher }) = stack.valid(state, reg)? else {
                self.record.flags |= EXCEPTION_STACK_INVALID;
                return Ok(self.ended());
            };
            self.block.current = reg;
            if handler == gates.bottom {
                self.save(state)?;
                return self.bottom(state);
            }
            if state.guards(handler) {
                self.save(state)?;
                return self.guard_caught(state);
            }
            let Some(nested) = gates.nested(handler) else {
                self.save(state)?;
                return self.call_handler(state, handler, Nested::Exception);
            };
            let (disposition, written) = nested.answer(self.record.flags, establisher);
            self.block.dispatcher = written.absent(Absent::Omitted, self.block.dispatcher);
            match after_exception(&mut self.block, &mut self.record, disposition, next) {
                Next::Search(following) => reg = following,
                other @ (Next::Continue | Next::Unhandled | Next::Raise(_)) => {
                    self.save(state)?;
                    return self.finish(state, other);
                }
            }
        }
    }

    /// ハンドラの答えの後の行き先へ進む。
    pub(super) fn finish(self, state: &mut dyn Delivering, next: Next) -> Result<Outcome, Halt> {
        match next {
            Next::Search(reg) => self.search(state, reg),
            Next::Continue => self.continue_through(state),
            Next::Unhandled => Ok(self.ended()),
            Next::Raise(code) => self.raise_nested(state, code),
        }
    }

    /// 配送の中から、元の例外を指す続けられない例外 `code` を上げる (RtlRaiseException)。新しい配送は
    /// 今の配送の状態の下に置き、CONTEXT は今の配送のものを使う。
    ///
    /// # 契約
    /// - 後: 番号 `code`、続けられない印、元の記録を指し、元のアドレスの記録を新しく配る @test(sake::guests seh::the_default_host_matches_windows) @test(a_delivery_calls_what_the_chain_holds)
    pub(super) fn raise_nested(&self, state: &mut dyn Delivering, code: u32) -> Result<Outcome, Halt> {
        let context = surely(guest(state).read::<716>(Va::new(self.block.context)), "配送の CONTEXT を読めない")?;
        let raised = ExceptionRecord::plain(code, EXCEPTION_NONCONTINUABLE, self.block.record, self.record.address);
        begin(state, (Kind::Exception, self.at), raised, &context)
    }

    /// 登録のハンドラ (または未処理の例外の関数) を呼ぶ前に、入れ子の登録を連なりへ積む。
    pub(super) fn push_nested(&mut self, state: &mut dyn Delivering, nested: Nested) -> Result<(), Halt> {
        let head = exception_list(state)?;
        self.block.frame = [head, state.gates().of(nested), self.block.current];
        set_exception_list(state, self.at.wrapping_add(BLOCK_FRAME))
    }

    /// 登録 [`Block::current`] のハンドラ `handler` を cdecl で `(記録, 登録, CONTEXT, 配送の文脈)` を渡して呼ぶ。
    ///
    /// # 契約
    /// - 後: 入れ子の登録を積み、配送の状態の下に戻り先と四つの引数を置いて、EBP を入れ子の登録のすぐ上の枠 ([`Block::call`])、ECX をハンドラ、EDX を入れ子の登録のハンドラ、他を 0 にし、方向のフラグを消してハンドラへ移る。置けなければプロセスを例外の番号で終える @test(sake::guests seh::the_default_host_matches_windows) @test(sake::guests sehframe::the_default_host_matches_windows)
    pub(super) fn call_handler(mut self, state: &mut dyn Delivering, handler: u32, nested: Nested) -> Result<Outcome, Halt> {
        self.block.stage = Stage::Handler;
        self.push_nested(state, nested)?;
        let dispatcher = self.at.wrapping_add(BLOCK_DISPATCHER);
        let gates = state.gates();
        let nested = gates.of(nested);
        let Block { record, current, context, .. } = self.block;
        self.block.call = [self.block.saved_ebp(), nested, record, current, context, dispatcher, handler];
        let args = [gates.returned, record, current, context, dispatcher];
        let regs = [
            (Reg::Ebp, self.at.wrapping_add(BLOCK_CALL)),
            (Reg::Eax, 0),
            (Reg::Ebx, 0),
            (Reg::Esi, 0),
            (Reg::Edi, 0),
            (Reg::Ecx, handler),
            (Reg::Edx, nested),
        ];
        self.enter(state, handler, (&args, &regs))
    }

    /// 配送の状態を書き、その下に `args` (戻り先と引数) を置き、汎用レジスタを `regs` にして `target` へ移る。
    pub(super) fn enter(&self, state: &mut dyn Delivering, target: u32, (args, regs): (&[u32], &[(Reg, u32)])) -> Result<Outcome, Halt> {
        let count = u32::try_from(args.len()).map_err(|_| super::thread::broken("引数の数"))?;
        let esp = Arguments { top: self.at, count }.esp();
        let words: Vec<u8> = args.iter().flat_map(|word| word.to_le_bytes()).collect();
        if !placed(state, &[(self.at, &self.block.bytes(self.at)), (esp, words.as_slice())])? {
            return Ok(self.ended());
        }
        let cpu = state.cpu()?;
        for &(reg, value) in regs {
            cpu.set_reg(reg, value);
        }
        cpu.set_reg(Reg::Esp, esp);
        cpu.eip = target;
        cpu.flags = Flags::from_bits(Clear { flags: cpu.flags.bits(), mask: Flags::DF }.apply());
        Ok(Outcome::Run)
    }
}
