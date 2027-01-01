//! 配送が触るもの: 例外を受けるスレッドの状態、ゲストのメモリ、例外ハンドラの連なり。

use kome::ProcessId;
use sake_core::end::Broken;
use sake_cpu::{Cpu, Reg};
use sake_mem::guest::Va;
use sake_winapi::error::WinError;
use sake_winapi::exception::Exception;
use sake_winapi::guest::{Guest, Memory, OrFault as _};
use sake_winapi::step::Halt;

use super::answers::Nested;
use super::vectored::List;

/// 連なりの終わりの印 (EXCEPTION_CHAIN_END)。
pub(crate) const NO_HANDLER: u32 = 0xFFFF_FFFF;
/// スレッド環境の、連なりの先頭の欄と、スタックの範囲の欄 (StackBase と StackLimit の二つの語)。
const EXCEPTION_LIST: u32 = 0;
const STACK: u32 = 4;

/// ゲストの呼び出し元へ戻る所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Back {
    /// 戻り先の番地。
    pub ret: u32,
    /// 戻った後の ESP。
    pub esp: u32,
}

/// 配送のためにスレッドの状態を変えた後、カーネルに頼むこと。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// 今の状態でスレッドを続ける。
    Run,
    /// 今の状態でこの例外を起こす。
    Raise(Exception),
    /// この例外でプロセスを終える。
    End(Exception),
    /// 呼び返しの例外を受け止めた関数を、最後のエラー `error` と FALSE で `back` へ戻す。
    Fail {
        /// 関数の呼び出し元。
        back: Back,
        /// 最後のエラー。
        error: WinError,
    },
}

/// 配送が使う境界の入口の番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gates {
    /// ハンドラが戻る所。
    pub returned: u32,
    /// 例外のハンドラを呼ぶ間に積む登録のハンドラ。
    pub exception: u32,
    /// 巻き戻しのハンドラを呼ぶ間に積む登録のハンドラ。
    pub unwind: u32,
    /// 連なりの底の登録のハンドラ。
    pub bottom: u32,
}

impl Gates {
    /// 入れ子の登録 `nested` のハンドラ。
    pub(super) const fn of(self, nested: Nested) -> u32 {
        match nested {
            Nested::Exception => self.exception,
            Nested::Unwind => self.unwind,
        }
    }

    /// `handler` が入れ子の登録のハンドラなら、その種類。
    pub(super) const fn nested(self, handler: u32) -> Option<Nested> {
        if handler == self.exception {
            Some(Nested::Exception)
        } else if handler == self.unwind {
            Some(Nested::Unwind)
        } else {
            None
        }
    }
}

/// 例外を配る一つのスレッドと、そのプロセス。
pub trait Delivering: Memory {
    /// スレッドのプロセス。
    fn process(&self) -> ProcessId;

    /// スレッドの状態。
    ///
    /// # Errors
    ///
    /// スレッドの状態が無い内部の障害。
    fn cpu(&mut self) -> Result<&mut Cpu, Halt>;

    /// スレッド環境の番地。
    ///
    /// # Errors
    ///
    /// スレッドの状態が無い内部の障害。
    fn environment(&self) -> Result<Va, Halt>;

    /// 境界の入口。
    fn gates(&self) -> Gates;

    /// `handler` が、呼び返しの例外を受け止める登録のハンドラの入口か。
    fn guards(&self, handler: u32) -> bool;

    /// 含むイメージの印 (NO_SEH と SafeSEH の表) が `handler` を許し、そこを実行できるか。
    ///
    /// # Errors
    ///
    /// メモリの経路の障害。
    fn callable(&mut self, handler: u32) -> Result<bool, Halt>;

    /// 32 ビットの配送から呼ぶ、未処理の例外の関数 (無いか、x64 のプログラムのものなら `None`)。
    fn filter(&self) -> Option<u32>;

    /// 一覧 `list` の、番号 `after` の登録の次の登録の番号とハンドラ。
    fn following(&self, list: List, after: Option<u32>) -> Option<(u32, u32)>;

    /// x64 のプログラムか。
    fn wide(&self) -> bool;

    /// 文字列の例外のために置いた、プロセスのヒープのブロックを解放する (0 なら何もしない)。
    fn release(&mut self, block: u32);

    /// 登録 `registration` を積んだ呼び返しと、その内側の呼び返しを捨てる。答えは、呼び返しを呼んだ関数の戻る所。
    /// その呼び返しが無ければ (ゲストが登録を作った) 何も捨てない。
    ///
    /// # Errors
    ///
    /// スレッドの状態が無い内部の障害。
    fn abandon(&mut self, registration: u32) -> Result<Option<Back>, Halt>;
}

/// 配送の途中で起きてはならないこと `what`。
pub(crate) const fn broken(what: &'static str) -> Halt {
    Halt::Broken(Broken::State(what))
}

/// 必ず触れられる所の読み書き。触れられなければ、障害 `what` にする。
pub(crate) fn surely<T>(result: Result<T, Halt>, what: &'static str) -> Result<T, Halt> {
    result.or_fault()?.map_err(|_| broken(what))
}

/// スレッドのプロセスのメモリ。
pub(super) fn guest(state: &mut dyn Delivering) -> Guest<'_> {
    let process = state.process();
    Guest::new(state, process)
}

/// 番地 `pieces` へ、それぞれのバイトを前から順に書く。書けない番地に着いたら偽。
pub(super) fn placed(state: &mut dyn Delivering, pieces: &[(u32, &[u8])]) -> Result<bool, Halt> {
    let mut guest = guest(state);
    for (at, bytes) in pieces {
        if guest.write(Va::new(*at), bytes).or_fault()?.is_err() {
            return Ok(false);
        }
    }
    Ok(true)
}

/// 例外ハンドラの連なりの先頭 (FS:[0])。
///
/// # Errors
///
/// スレッド環境を読めない内部の障害。
pub fn exception_list(state: &mut dyn Delivering) -> Result<u32, Halt> {
    let at = state.environment()?.wrapping_add(EXCEPTION_LIST);
    let [head] = surely(guest(state).words(at), "スレッド環境を読めない")?;
    Ok(head)
}

/// 例外ハンドラの連なりの先頭 (FS:[0]) を `head` にする。
///
/// # Errors
///
/// スレッド環境へ書けない内部の障害。
pub fn set_exception_list(state: &mut dyn Delivering, head: u32) -> Result<(), Halt> {
    let at = state.environment()?.wrapping_add(EXCEPTION_LIST);
    surely(guest(state).write_words(at, &[head]), "スレッド環境へ書けない")
}

/// 呼び出し元 `back` へ、EAX を `value` にして戻る。
pub(super) fn resume(state: &mut dyn Delivering, back: Back, value: u32) -> Result<Outcome, Halt> {
    let cpu = state.cpu()?;
    cpu.set_reg(Reg::Eax, value);
    cpu.set_reg(Reg::Esp, back.esp);
    cpu.eip = back.ret;
    Ok(Outcome::Run)
}

/// スレッドのスタックの範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stack {
    /// 上の端 (StackBase)。
    pub base: u32,
    /// 使える下の端 (StackLimit)。
    pub limit: u32,
}

/// 連なりの登録の語。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Registration {
    /// 次の登録。
    pub(super) next: u32,
    /// ハンドラ。
    pub(super) handler: u32,
    /// 三つ目の語 (入れ子の登録の、呼んでいた登録)。
    pub(super) establisher: u32,
}

impl Stack {
    /// スレッド環境の範囲。
    ///
    /// # Errors
    ///
    /// スレッド環境を読めない内部の障害。
    pub fn of(state: &mut dyn Delivering) -> Result<Self, Halt> {
        let at = state.environment()?.wrapping_add(STACK);
        let [base, limit] = surely(guest(state).words(at), "スレッド環境を読めない")?;
        Ok(Self { base, limit })
    }

    /// 番地 `at` がスタックの中の 4 バイトの境にあり、`words` 個の語が収まるか。
    ///
    /// # 契約
    /// - 後: `at` が範囲の中の 4 の倍数で、語の終わりが上の端を超えないとき真 @test(a_registration_lies_inside_the_stack)
    pub(super) fn holds(self, at: u32, words: u32) -> bool {
        at >= self.limit && at.is_multiple_of(4) && words.checked_mul(4).and_then(|bytes| at.checked_add(bytes)).is_some_and(|end| end <= self.base)
    }

    /// 番地 `at` がスタックの中か。
    pub(super) fn covers(self, at: u32) -> bool {
        (self.limit..self.base).contains(&at)
    }

    /// 登録 `reg`。スタックの外か読めなければ `None`。三つ目の語は、スタックの外か読めなければ 0 (底の登録はスタックの終わりにある)。
    ///
    /// # 契約
    /// - 拒む: スタックの外、4 バイトの境でない、または二つの語を読めなければ `None`
    /// - 後: 登録の語 @test(a_delivery_calls_what_the_chain_holds) @test(sake::guests sehunhandled::the_default_host_matches_windows)
    pub(super) fn registration(self, state: &mut dyn Delivering, reg: u32) -> Result<Option<Registration>, Halt> {
        if !self.holds(reg, 2) {
            return Ok(None);
        }
        let mut guest = guest(state);
        let Ok([next, handler]) = guest.words(Va::new(reg)).or_fault()? else { return Ok(None) };
        let third = reg.wrapping_add(8);
        let mut establisher = 0;
        if self.holds(third, 1)
            && let Ok([word]) = guest.words(Va::new(third)).or_fault()?
        {
            establisher = word;
        }
        Ok(Some(Registration { next, handler, establisher }))
    }

    /// 登録 `reg` を、スタックの中の呼べるハンドラ (RtlIsValidHandler) を持つものとして読む。
    ///
    /// # 契約
    /// - 拒む: 登録を読めないか、ハンドラがスタックの中か、入口でもイメージの許す実行できる所でもなければ `None`
    /// - 後: 登録の語 @test(a_delivery_calls_what_the_chain_holds) @test(sake::guests sehunhandled::the_default_host_matches_windows)
    pub(super) fn valid(self, state: &mut dyn Delivering, reg: u32) -> Result<Option<Registration>, Halt> {
        let Some(found) = self.registration(state, reg)? else { return Ok(None) };
        if self.covers(found.handler) {
            return Ok(None);
        }
        let gates = state.gates();
        let ours = gates.nested(found.handler).is_some() || found.handler == gates.bottom || state.guards(found.handler);
        Ok((ours || state.callable(found.handler)?).then_some(found))
    }
}
