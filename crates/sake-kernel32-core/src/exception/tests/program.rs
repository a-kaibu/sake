//! 配送を受ける模型のスレッド: メモリはスタックとスレッド環境だけで、ハンドラは呼ばれた所と引数を覚えて、決めた答えを返す。

use kome::ProcessId;
use proptest::prelude::*;
use sake_cpu::{Cpu, Reg};
use sake_mem::guest::Va;
use sake_ordered::BTreeMap;
use sake_winapi::guest::{Guest, sole_process};
use sake_winapi::step::Halt;

use crate::exception::record::ExceptionRecord;
use crate::exception::returned::exception_returned;
use crate::exception::thread::{Back, Delivering, Gates, Outcome, broken, exception_list, set_exception_list};
use crate::exception::vectored::{List, Place, Vectored};

/// スタックの範囲。
const LIMIT: u32 = 0x1_0000;
pub(super) const BASE: u32 = 0x1_4000;
/// 登録を並べる所と、例外が起きた時の ESP。
pub(super) const CHAIN: u32 = 0x1_3800;
pub(super) const ESP: u32 = 0x1_3000;
/// スレッド環境。
const ENVIRONMENT: u32 = 0x2_0000;
/// 境界の入口。
pub(super) const GATES: Gates = Gates { returned: 0x9000_0000, exception: 0x9000_0010, unwind: 0x9000_0020, bottom: 0x9000_0030 };
/// 呼び返しの登録のハンドラ。
pub(super) const GUARD: u32 = 0x9000_0040;
/// 連なりのハンドラ、ベクタ化されたハンドラ、未処理の例外の関数の番地の始め。
pub(super) const HANDLERS: u32 = 0x40_0000;
pub(super) const VECTORED: u32 = 0x50_0000;
pub(super) const FILTER: u32 = 0x60_0000;
/// 連なりの終わりの印。
pub(super) const END: u32 = 0xFFFF_FFFF;

/// ハンドラの一度の呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Call {
    /// 呼ばれた番地。
    pub(super) handler: u32,
    /// 渡された記録。
    pub(super) record: ExceptionRecord,
    /// 渡された登録 (連なりのハンドラだけ)。
    pub(super) registration: Option<u32>,
}

/// 模型のスレッドとそのプログラム。
pub(super) struct Program {
    pub(super) memory: BTreeMap<u32, u8>,
    pub(super) cpu: Cpu,
    pub(super) vectored: Vectored,
    pub(super) filter: Option<u32>,
    /// ハンドラの番地ごとの答え。無い番地は 1 (ExceptionContinueSearch)、ベクタ化されたハンドラと関数は 0。
    pub(super) answers: BTreeMap<u32, u32>,
    pub(super) calls: Vec<Call>,
    pub(super) released: Vec<u32>,
    /// 呼び返しの登録と、呼び返しを呼んだ関数の戻る所。
    pub(super) guarded: Vec<(u32, Back)>,
}

sake_winapi::forward_memory!(Program, memory);

impl Delivering for Program {
    fn process(&self) -> ProcessId {
        sole_process()
    }

    fn cpu(&mut self) -> Result<&mut Cpu, Halt> {
        Ok(&mut self.cpu)
    }

    fn environment(&self) -> Result<Va, Halt> {
        Ok(Va::new(ENVIRONMENT))
    }

    fn gates(&self) -> Gates {
        GATES
    }

    fn guards(&self, handler: u32) -> bool {
        handler == GUARD
    }

    fn callable(&mut self, handler: u32) -> Result<bool, Halt> {
        Ok((HANDLERS..VECTORED).contains(&handler))
    }

    fn filter(&self) -> Option<u32> {
        self.filter
    }

    fn following(&self, list: List, after: Option<u32>) -> Option<(u32, u32)> {
        self.vectored.following(list, after)
    }

    fn wide(&self) -> bool {
        false
    }

    fn release(&mut self, block: u32) {
        self.released.push(block);
    }

    fn abandon(&mut self, registration: u32) -> Result<Option<Back>, Halt> {
        let Some(index) = self.guarded.iter().rposition(|(reg, _)| *reg == registration) else { return Ok(None) };
        let found = self.guarded.get(index).map(|(_, back)| *back);
        self.guarded.truncate(index);
        Ok(found)
    }
}

impl Program {
    /// `handlers` を内側から順に積み、底の登録で終わる連なりを持つスレッド。`gaps` は登録の間に空ける語の数。
    pub(super) fn new(handlers: &[u32], gaps: &[u32]) -> Result<Self, Halt> {
        let memory = (LIMIT..BASE).chain(ENVIRONMENT..ENVIRONMENT.saturating_add(12)).map(|at| (at, 0)).collect();
        let mut cpu = Cpu::new(0);
        cpu.set_reg(Reg::Esp, ESP);
        let mut program = Self { memory, cpu, vectored: Vectored::new(), filter: None, answers: BTreeMap::new(), calls: Vec::new(), released: Vec::new(), guarded: Vec::new() };
        program.write(ENVIRONMENT, &[END, BASE, LIMIT])?;
        let mut at = CHAIN;
        let mut placed = Vec::new();
        for (handler, gap) in handlers.iter().chain([&GATES.bottom]).zip(gaps.iter().chain(std::iter::repeat(&0))) {
            at = at.saturating_add(gap.saturating_mul(4));
            placed.push((at, *handler));
            at = at.saturating_add(8);
        }
        let mut next = END;
        for (reg, handler) in placed.into_iter().rev() {
            program.write(reg, &[next, handler])?;
            next = reg;
        }
        set_exception_list(&mut program, next)?;
        Ok(program)
    }

    /// 番地 `at` の語を書く。
    pub(super) fn write(&mut self, at: u32, words: &[u32]) -> Result<(), Halt> {
        Guest::sole(&mut self.memory).write_words(Va::new(at), words)
    }

    /// 番地 `at` の語。
    pub(super) fn words<const N: usize>(&mut self, at: u32) -> Result<[u32; N], Halt> {
        Guest::sole(&mut self.memory).words(Va::new(at))
    }

    /// 例外のハンドラ `handlers` をこの順にベクタ化された一覧へ積む。
    pub(super) fn vectored(&mut self, handlers: &[u32]) {
        for handler in handlers {
            assert!(self.vectored.add(List::Exceptions, Place::Last, *handler).is_some(), "番号が尽きた");
        }
    }

    /// 連なりの登録を内側から順に。
    pub(super) fn chain(&mut self) -> Result<Vec<u32>, Halt> {
        let mut found = Vec::new();
        let mut reg = exception_list(self)?;
        while reg != END {
            found.push(reg);
            [reg] = self.words(reg)?;
        }
        Ok(found)
    }

    /// 呼ばれたハンドラを、どれでもない番地へ戻るか、続けるのでなくなるまで走らせる。
    pub(super) fn run(&mut self, start: Outcome) -> Result<Outcome, Halt> {
        let mut outcome = start;
        while outcome == Outcome::Run && (HANDLERS..HANDLERS.saturating_mul(2)).contains(&self.cpu.eip) {
            outcome = self.step()?;
        }
        Ok(outcome)
    }

    /// 今の EIP のハンドラが、引数を覚えて答え、境界の入口へ戻る。
    pub(super) fn step(&mut self) -> Result<Outcome, Halt> {
        let (handler, esp) = (self.cpu.eip, self.cpu.reg(Reg::Esp));
        let [ret, first, second] = self.words(esp)?;
        // 連なりのハンドラは (記録, 登録, …) の cdecl、他は (EXCEPTION_POINTERS) の stdcall。
        let chained = handler < VECTORED;
        let (record, registration, popped) = if chained {
            (first, Some(second), 4)
        } else {
            let [record] = self.words(first)?;
            (record, None, 8)
        };
        let record = ExceptionRecord::from_bytes(&Guest::sole(&mut self.memory).read::<80>(Va::new(record))?);
        self.calls.push(Call { handler, record, registration });
        self.cpu.set_reg(Reg::Eax, self.answers.get(&handler).map_or(u32::from(chained), |answer| *answer));
        self.cpu.set_reg(Reg::Esp, esp.saturating_add(popped));
        if ret != GATES.returned {
            return Err(broken("ハンドラの戻り先"));
        }
        exception_returned(self, ret)
    }

    /// 呼ばれたハンドラの番地と、記録の番号とフラグ。
    pub(super) fn seen(&self) -> Vec<(u32, u32, u32)> {
        self.calls.iter().map(|call| (call.handler, call.record.code, call.record.flags)).collect()
    }
}

/// ハンドラの番地の列 (番号の順) と、登録の間の語の数。
pub(super) fn any_chain() -> impl Strategy<Value = (Vec<u32>, Vec<u32>)> {
    prop::collection::vec(0u32..5, 0..6).prop_map(|gaps| ((0u32..).zip(&gaps).map(|(index, _)| HANDLERS.saturating_add(index)).collect(), gaps))
}
