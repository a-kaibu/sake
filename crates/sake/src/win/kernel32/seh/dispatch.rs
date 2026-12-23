//! 例外の配送 (KiUserExceptionDispatcher と RtlDispatchException): 連なりの登録を内側から確かめて
//! ハンドラを呼び、その答えで続けるか、次へ進むか、プロセスを終える。底の登録は [`super::bottom`]。

use crate::win::abi::{self, Guest};
use super::context::{CONTEXT_BYTES, decode, encode};
use super::*;

/// ハンドラの答えの後。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Next {
    /// この登録 (次の登録) から探し続ける。
    Search(u32),
    /// CONTEXT で続ける。
    Continue,
    /// どの登録も処理しない。
    Unhandled,
    /// この番号の例外 (続けられない、元の例外を指す) を上げる。
    Raise(u32),
}

/// ハンドラの答えを受けて、記録と配送の状態を変え、次を決める (RtlDispatchException の答えの扱い)。
/// `next` は答えた登録の次の登録。
///
/// # 契約
/// - 後: 答えた登録が入れ子の一番外なら入れ子の印を消す。続けるなら (続けられない例外は STATUS_NONCONTINUABLE_EXCEPTION)、探し続けるなら (スタックが壊れていれば未処理) 次の登録、入れ子なら印を立てて一番外の登録を覚えて次の登録、他の答えは STATUS_INVALID_DISPOSITION @test(sake::guests seh::the_default_host_matches_windows) @test(each_disposition_leads_where_windows_goes)
/// - 変える: block.nested, record.flags
///
/// 篩型で絞らない: 語はどの値でも (ゲストとの間で移すだけ)
#[flux_rs::spec(fn(&mut Block, &mut ExceptionRecord, Disposition, u32) -> Next)]
pub(super) const fn after_exception(block: &mut Block, record: &mut ExceptionRecord, disposition: Disposition, next: u32) -> Next {
    if block.nested == block.current {
        record.flags &= !EXCEPTION_NESTED_CALL;
        block.nested = 0;
    }
    match disposition {
        Disposition::ContinueExecution if record.flags & EXCEPTION_NONCONTINUABLE != 0 => Next::Raise(STATUS_NONCONTINUABLE_EXCEPTION),
        Disposition::ContinueExecution => Next::Continue,
        Disposition::ContinueSearch if record.flags & EXCEPTION_STACK_INVALID != 0 => Next::Unhandled,
        Disposition::ContinueSearch => Next::Search(next),
        Disposition::Nested => {
            record.flags |= EXCEPTION_NESTED_CALL;
            if block.dispatcher > block.nested {
                block.nested = block.dispatcher;
            }
            Next::Search(next)
        }
        Disposition::Collided | Disposition::Invalid => Next::Raise(STATUS_INVALID_DISPOSITION),
    }
}

/// 登録 `reg` がスタック (`limit` から `base` の手前) の中の 4 バイトの境にあり、二つの語が収まるか。
///
/// # 契約
/// - 後: `limit <= reg`、`reg + 8 <= base`、`reg` が 4 の倍数のとき真 @test(each_disposition_leads_where_windows_goes)
///
/// 篩型で絞らない: 番地はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32, u32, u32) -> bool)]
pub(super) const fn on_stack(reg: u32, limit: u32, base: u32) -> bool {
    reg >= limit && reg.is_multiple_of(4) && match reg.checked_add(8) {
        Some(end) => end <= base,
        None => false,
    }
}

/// 入れ子の登録のハンドラの引数から、記録のフラグと登録の三つ目の語 (呼んでいた登録)。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 記録 `record` のフラグと、登録 `frame` の三つ目の語。読めなければ、その fault
/// - 変える: env
/// - 失敗: 変えうる env — 読むために借りる
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(ProcessId, &mut Env, u32, u32) -> Result<Result<(u32, u32), MemFault>, End>)]
fn nested_fields(process: ProcessId, env: &mut Env<'_>, record: u32, frame: u32) -> Result<Result<(u32, u32), MemFault>, End> {
    let flags = abi::read_value::<u32>(process, env, Va::new(record).wrapping_add(4));
    let establisher = flags.and_then(|flags| Ok((flags, abi::read_value::<u32>(process, env, Va::new(frame).wrapping_add(8))?)));
    establisher.or_fault()
}

impl Windows {
    /// ゲストの中で例外が起きた: スレッドのスタックへ CONTEXT と記録を置き、例外ハンドラの連なりへ配る。
    ///
    /// # 契約
    /// - 拒む: 共有の利用者データの例外、スレッドの状態が無い、スレッド環境を読めない、またはスレッドを続けられずプロセスも終えられなければ `End`
    /// - 後: 例外のアドレスを EIP にした CONTEXT と記録を置いて連なりへ配る。どれも処理せず未処理の例外の関数も無ければ、例外を覚えてプロセスを例外の番号で終える @test(sake::guests seh::the_default_host_matches_windows) @test(sake::guests sehunhandled::the_default_host_matches_windows) @test(sake::guests seh::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — スタックへ書いた後で止まる @test(an_unmappable_host_failure_stops_the_run)
    pub fn raise(&mut self, env: &mut Env<'_>, thread: ThreadId, exception: Exception) -> Result<(), End> {
        self.quiet_ended(env)?;
        if let Detail::Access(touched) = exception.detail
            && (SHARED_FIRST..=SHARED_LAST).contains(&touched.addr)
        {
            return Err(End::Unsupported(Unsupported::SharedUserData(exception)));
        }
        // x64 のコードの例外も、間にある 32 ビットの関数のハンドラには 32 ビットの形で配る。
        self.leave_wide(thread);
        let cpu = self.core.threads.get(&thread).ok_or(state("スレッドの状態が無い"))?.cpu;
        self.dispatch(env, thread, cpu.reg(Reg::Esp), ExceptionRecord::of(exception), &encode(&cpu, exception.eip))
    }

    /// スタックの `sp` の下へ CONTEXT `context` と記録 `record` と配送の状態を置き、連なりの先頭から配る。
    ///
    /// # 契約
    /// - 拒む: スレッドの状態が無い、スレッド環境を読めない、またはスレッドを続けられずプロセスも終えられなければ `End`
    /// - 後: `sp` の下の 4 バイトの境に CONTEXT、その下に記録と配送の状態を置いて連なりの先頭から配る。置けなければ (スタックが尽きた) プロセスを例外の番号で終える @test(sake::guests seh::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — スタックへ書いた後で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, u32, ExceptionRecord, &[u8; 716]) -> Result<(), End>)]
    pub(super) fn dispatch(&mut self, env: &mut Env<'_>, thread: ThreadId, sp: u32, record: ExceptionRecord, context: &[u8; 716]) -> Result<(), End> {
        self.dispatch_as(env, thread, (Kind::Exception, sp), record, context)
    }

    /// 種類 `kind` の配送を [`Windows::dispatch`] と同じに始める。`sp` は配送の状態の [`Block::origin`] にも残す。
    ///
    /// # 契約
    /// - 拒む: スレッドの状態が無い、スレッド環境を読めない、またはスレッドを続けられずプロセスも終えられなければ `End`
    /// - 後: `sp` の下の 4 バイトの境に CONTEXT、その下に記録と配送の状態を置いてベクタ化されたハンドラから配る。置けなければ (スタックが尽きた) プロセスを例外の番号で終える @test(sake::guests seh::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — スタックへ書いた後で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, (Kind, u32), ExceptionRecord, &[u8; 716]) -> Result<(), End>)]
    pub(super) fn dispatch_as(&mut self, env: &mut Env<'_>, thread: ThreadId, (kind, sp): (Kind, u32), record: ExceptionRecord, context: &[u8; 716]) -> Result<(), End> {
        let ctx = sp.wrapping_sub(CONTEXT_BYTES) & !3;
        let rec = ctx.wrapping_sub(RECORD_BYTES);
        let at = rec.wrapping_sub(BLOCK_BYTES);
        let mut block = Block::new(kind, rec, ctx, 0);
        block.origin = sp;
        let pieces: [(u32, &[u8]); 3] = [(ctx, context.as_slice()), (rec, &record.bytes()), (at, &block.bytes(at))];
        if abi::write_pieces(self.core.process, env, &pieces).or_fault()?.is_err() {
            return self.terminate(env, record);
        }
        self.vectored_after(env, thread, at, block, record, None)
    }

    /// ベクタ化された例外のハンドラがどれも処理しなかった: 連なりの先頭から配る。
    ///
    /// # 契約
    /// - 前: `at` は `block` を置いた所 @caller
    /// - 拒む: スレッドの状態が無い、スレッド環境を読めない、またはスレッドを続けられずプロセスも終えられなければ `End`
    /// - 後: 連なりの先頭 (FS:[0]) から探す @test(sake::guests seh::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — 配送の状態を書いた後で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, u32, Block, ExceptionRecord) -> Result<(), End>)]
    pub(super) fn search_chain(&mut self, env: &mut Env<'_>, thread: ThreadId, at: u32, block: Block, record: ExceptionRecord) -> Result<(), End> {
        let head = self.exception_list(env, thread)?;
        self.search(env, thread, at, block, record, head)
    }

    /// スレッド環境の例外ハンドラの連なりの先頭 (FS:[0])。
    ///
    /// # 契約
    /// - 拒む: スレッドの状態が無いかスレッド環境を読めなければ `End`
    /// - 後: スレッド環境の ExceptionList の値
    /// - 変える: env
    /// - 失敗: 変えうる env — 読めない理由を覚える
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&Self, &mut Env, ThreadId) -> Result<u32, End>)]
    pub(super) fn exception_list(&self, env: &mut Env<'_>, thread: ThreadId) -> Result<u32, End> {
        let teb = self.core.threads.get(&thread).ok_or(state("スレッドの状態が無い"))?.teb;
        abi::read_value::<u32>(self.core.process, env, teb.wrapping_add(TEB_EXCEPTION_LIST)).or_fault()?.map_err(|_| state("スレッド環境を読めない"))
    }

    /// 例外ハンドラの連なりの先頭 (FS:[0]) を `head` にする。
    ///
    /// # 契約
    /// - 拒む: スレッドの状態が無いかスレッド環境へ書けなければ `End`
    /// - 後: スレッド環境の ExceptionList が `head`
    /// - 変える: env
    /// - 失敗: 変えうる env — 書いた後で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&Self, &mut Env, ThreadId, u32) -> Result<(), End>)]
    pub(super) fn set_exception_list(&self, env: &mut Env<'_>, thread: ThreadId, head: u32) -> Result<(), End> {
        let teb = self.core.threads.get(&thread).ok_or(state("スレッドの状態が無い"))?.teb;
        abi::write_u32(self.core.process, env, teb.wrapping_add(TEB_EXCEPTION_LIST), head).or_fault()?.map_err(|_| state("スレッド環境へ書けない"))
    }

    /// スレッドのスタックの範囲 (StackLimit と StackBase)。
    ///
    /// # 契約
    /// - 拒む: スレッドの状態が無いかスレッド環境を読めなければ `End`
    /// - 後: スレッド環境の StackLimit と StackBase
    /// - 変える: env
    /// - 失敗: 変えうる env — 読めない理由を覚える
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&Self, &mut Env, ThreadId) -> Result<(u32, u32), End>)]
    pub(in crate::win::kernel32) fn stack_limits(&self, env: &mut Env<'_>, thread: ThreadId) -> Result<(u32, u32), End> {
        let teb = self.core.threads.get(&thread).ok_or(state("スレッドの状態が無い"))?.teb;
        let read = abi::read_value::<[u8; 8]>(self.core.process, env, Va::new(teb.wrapping_add(TEB_STACK_BASE).get())).or_fault()?.map_err(|_| state("スレッド環境を読めない"))?;
        let [b0, b1, b2, b3, l0, l1, l2, l3] = read;
        Ok((u32::from_le_bytes([l0, l1, l2, l3]), u32::from_le_bytes([b0, b1, b2, b3])))
    }

    /// 登録 `reg` の次の登録とハンドラと、その後の語 (入れ子の登録の、呼んでいた登録)。スタックの外か
    /// 読めなければ `None`。
    ///
    /// # 契約
    /// - 拒む: スタックの外、4 バイトの境でない、または二つの語を読めなければ `None`
    /// - 後: 登録の二つの語 (次の登録、ハンドラ) と、三つ目の語 (スタックの外か読めなければ 0。底の登録はスタックの終わりにある) @test(sake::guests sehunhandled::the_default_host_matches_windows)
    /// - 変える: env
    /// - 失敗: 変えうる env — 読むために借りる。ゲストの状態は変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&Self, &mut Env, u32, (u32, u32)) -> Result<Option<[u32; 3]>, End>)]
    pub(super) fn registration(&self, env: &mut Env<'_>, reg: u32, limits: (u32, u32)) -> Result<Option<[u32; 3]>, End> {
        let (limit, base) = limits;
        if !on_stack(reg, limit, base) {
            return Ok(None);
        }
        let read = abi::read_value::<[u8; 8]>(self.core.process, env, Va::new(reg)).or_fault()?;
        let Ok(bytes) = read else { return Ok(None) };
        let [next, handler]: [u32; 2] = bytes_words(&bytes);
        let third = reg.wrapping_add(8);
        let establisher = if on_stack(third, limit, base.saturating_add(4)) {
            abi::read_value::<u32>(self.core.process, env, Va::new(third)).or_fault()?.unwrap_or(0)
        } else {
            0
        };
        Ok(Some([next, handler, establisher]))
    }

    /// ハンドラ `handler` を呼んでよいか (RtlIsValidHandler): スタックの外で、含むイメージの印
    /// (NO_SEH と SafeSEH の表) が許し、実行できる所。
    ///
    /// # 契約
    /// - 拒む: メモリを扱えなければ `End`
    /// - 後: スタックの範囲の外で、含むイメージがあればその印が許し、実行を許すページなら真 @test(sake::guests sehunhandled::the_default_host_matches_windows)
    /// - 変える: env
    /// - 失敗: 変えうる env — 読むために借りる。ゲストの状態は変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&Self, &mut Env, u32, (u32, u32)) -> Result<bool, End>)]
    pub(super) fn valid_handler(&self, env: &mut Env<'_>, handler: u32, limits: (u32, u32)) -> Result<bool, End> {
        let (limit, base) = limits;
        if (limit..base).contains(&handler) {
            return Ok(false);
        }
        if Self::nested_of(handler).is_some() || handler == Self::bottom_gate() {
            return Ok(true);
        }
        if !self.image_allows(handler) {
            return Ok(false);
        }
        Ok(abi::probe(self.core.process, env, Va::new(handler), 1, sake_cpu::exec::Access::Execute).or_fault()?.is_ok())
    }

    /// 配送の記録のフラグ `flags` と状態を書き戻す。記録の他の欄は書かない (Windows 実機も配る間に書き換えるのはフラグだけ。
    /// 渡された記録が読めて書けない所なら、書き足す前に access violation にしてある)。記録の全体を書き直せないように、
    /// 記録ではなくフラグだけを受け取る。
    ///
    /// # 契約
    /// - 拒む: 書けなければ `End` (置いた所か、フラグを書けると確かめた記録なので書ける)
    /// - 後: `flags` を記録のフラグ `block.record + 4` に、状態を `at` に書いた
    /// - 変える: env
    /// - 失敗: 変えうる env — 書いた後で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&Self, &mut Env, u32, &Block, u32) -> Result<(), End>)]
    pub(super) fn save_block(&self, env: &mut Env<'_>, at: u32, block: &Block, flags: u32) -> Result<(), End> {
        let pieces: [(u32, &[u8]); 2] = [(block.record.wrapping_add(4), &flags.to_le_bytes()), (at, &block.bytes(at))];
        abi::write_pieces(self.core.process, env, &pieces).or_fault()?.map_err(|_| state("配送の状態へ書けない"))
    }

    /// 登録 `reg` から連なりを探す。入れ子の登録はその場で答え、他の登録はハンドラを呼ぶ。
    ///
    /// # 契約
    /// - 前: `at` は `block` を置いた所 @caller
    /// - 拒む: スレッドの状態が無い、スレッド環境を読めない、またはスレッドを続けられずプロセスも終えられなければ `End`
    /// - 後: 連なりの終わり、スタックの外の登録、または呼べないハンドラなら (底に届かない) プロセスを例外の番号で終える。底の登録は底の扱い、入れ子の登録はその答えで進み、他はそのハンドラを呼ぶ @test(sake::guests seh::the_default_host_matches_windows) @test(sake::guests sehunhandled::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — 配送の状態を書いた後で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, u32, Block, ExceptionRecord, u32) -> Result<(), End>)]
    fn search(&mut self, env: &mut Env<'_>, thread: ThreadId, at: u32, block: Block, record: ExceptionRecord, start: u32) -> Result<(), End> {
        let (mut block, mut record) = (block, record);
        let limits = self.stack_limits(env, thread)?;
        let mut reg = start;
        loop {
            if reg == NO_HANDLER {
                return self.terminate(env, record);
            }
            let found = self.registration(env, reg, limits)?;
            let [next, handler, establisher] = match found {
                Some(words @ [_, handler, _]) if self.valid_handler(env, handler, limits)? => words,
                Some(_) | None => {
                    record.flags |= EXCEPTION_STACK_INVALID;
                    return self.terminate(env, record);
                }
            };
            block.current = reg;
            if handler == Self::bottom_gate() {
                self.save_block(env, at, &block, record.flags)?;
                return self.bottom(env, thread, at, block);
            }
            let Some(nested) = Self::nested_of(handler) else {
                self.save_block(env, at, &block, record.flags)?;
                return self.call_handler(env, thread, at, block, handler, Nested::Exception);
            };
            let (disposition, written) = nested.answer(record.flags, establisher);
            block.dispatcher = written.unwrap_or(block.dispatcher);
            match after_exception(&mut block, &mut record, disposition, next) {
                Next::Search(following) => reg = following,
                other @ (Next::Continue | Next::Unhandled | Next::Raise(_)) => {
                    self.save_block(env, at, &block, record.flags)?;
                    return self.finish(env, thread, at, block, record, other);
                }
            }
        }
    }

    /// ハンドラの答えの後の、探し続ける以外の行き先。
    ///
    /// # 契約
    /// - 前: `at` は `block` を置いた所 @caller
    /// - 拒む: スレッドの状態が無い、またはスレッドを続けられずプロセスも終えられなければ `End`
    /// - 後: 続けるなら CONTEXT で続け、未処理ならプロセスを例外の番号で終え、例外なら元の例外を指す例外を上げ、探し続けるなら次の登録から探す
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — スタックかスレッド環境へ書いた後で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, u32, Block, ExceptionRecord, Next) -> Result<(), End>)]
    fn finish(&mut self, env: &mut Env<'_>, thread: ThreadId, at: u32, block: Block, record: ExceptionRecord, next: Next) -> Result<(), End> {
        match next {
            Next::Search(reg) => self.search(env, thread, at, block, record, reg),
            Next::Continue => self.continue_through(env, thread, at, block),
            Next::Unhandled => self.terminate(env, record),
            Next::Raise(code) => self.raise_nested(env, thread, at, &block, &record, code),
        }
    }

    /// 配送の中から、元の例外を指す続けられない例外 `code` を上げる (RtlRaiseException)。新しい配送は
    /// 今の配送の状態の下に置き、CONTEXT は今の配送のものを使う。
    ///
    /// # 契約
    /// - 前: `at` は `block` を置いた所 @caller
    /// - 拒む: CONTEXT を読めない、またはスレッドを続けられずプロセスも終えられなければ `End`
    /// - 後: 番号 `code`、続けられない印、元の記録を指し、元のアドレスの記録を新しく配る @test(sake::guests seh::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — スタックかスレッド環境へ書いた後で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, u32, &Block, &ExceptionRecord, u32) -> Result<(), End>)]
    pub(super) fn raise_nested(&mut self, env: &mut Env<'_>, thread: ThreadId, at: u32, block: &Block, record: &ExceptionRecord, code: u32) -> Result<(), End> {
        let context = abi::read_value::<[u8; 716]>(self.core.process, env, Va::new(block.context)).or_fault()?.map_err(|_| state("配送の CONTEXT を読めない"))?;
        let raised = ExceptionRecord::plain(code, EXCEPTION_NONCONTINUABLE, block.record, record.address);
        self.dispatch(env, thread, at, raised, &context)
    }

    /// 登録のハンドラ (または未処理の例外の関数) を呼ぶ前に、入れ子の登録を連なりへ積む。
    ///
    /// # 契約
    /// - 拒む: スレッド環境を読み書きできなければ `End`
    /// - 後: `block.frame` が (今の先頭、`nested` の入れ子の登録のハンドラ、`establisher`) で、連なりの先頭がその登録
    /// - 変える: block.frame, env
    /// - 失敗: 変えうる env — 書いた後で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&Self, &mut Env, ThreadId, u32, &mut Block, Nested, u32) -> Result<(), End>)]
    pub(super) fn push_nested(&self, env: &mut Env<'_>, thread: ThreadId, at: u32, block: &mut Block, nested: Nested, establisher: u32) -> Result<(), End> {
        let head = self.exception_list(env, thread)?;
        block.frame = [head, Self::nested_gate(nested), establisher];
        self.set_exception_list(env, thread, at.wrapping_add(BLOCK_FRAME))
    }

    /// 登録 `block.current` のハンドラ `handler` を cdecl で `(記録, 登録, CONTEXT, 配送の文脈)` を渡して呼ぶ。
    /// 戻り先は境界の入口 EXCEPTION_RETURN。
    ///
    /// # 契約
    /// - 前: `at` は `block` を置いた所 @caller
    /// - 拒む: スレッドの状態が無い、スレッド環境を読み書きできない、またはスレッドを続けられずプロセスも終えられなければ `End`
    /// - 後: 入れ子の登録を積み、配送の状態の下に戻り先と四つの引数を置いて、EBP を入れ子の登録のすぐ上の枠 ([`Block::call`])、ECX をハンドラ、EDX を入れ子の登録のハンドラ、他を 0 にし、方向のフラグを消してハンドラへ移る。置けなければプロセスを例外の番号で終える @test(sake::guests seh::the_default_host_matches_windows)
    /// - 変える: env, self.core
    /// - 失敗: 変えうる env, self.core — スタックかスレッド環境へ書いた後で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, u32, Block, u32, Nested) -> Result<(), End>)]
    pub(super) fn call_handler(&mut self, env: &mut Env<'_>, thread: ThreadId, at: u32, block: Block, handler: u32, nested: Nested) -> Result<(), End> {
        let mut block = block;
        block.stage = Stage::Handler;
        let establisher = block.current;
        self.push_nested(env, thread, at, &mut block, nested, establisher)?;
        let dispatcher = at.wrapping_add(BLOCK_DISPATCHER);
        let nested = Self::nested_gate(nested);
        block.call = [block.saved_ebp(), nested, block.record, block.current, block.context, dispatcher, handler];
        let args = [Self::exception_return_gate(), block.record, block.current, block.context, dispatcher];
        let regs = [
            (Reg::Ebp, at.wrapping_add(BLOCK_CALL)),
            (Reg::Eax, 0),
            (Reg::Ebx, 0),
            (Reg::Esi, 0),
            (Reg::Edi, 0),
            (Reg::Ecx, handler),
            (Reg::Edx, nested),
        ];
        self.enter_guest(env, thread, at, &block, handler, (&args, &regs))
    }

    /// 配送の状態を書き、その下に `args` (戻り先と引数) を置き、汎用レジスタを `regs` にして `target` へ移る。
    ///
    /// # 契約
    /// - 前: `at` は `block` を置いた所 @caller
    /// - 拒む: スレッドの状態が無い、またはスレッドを続けられずプロセスも終えられなければ `End`
    /// - 後: 状態を書き、ESP を置いた戻り先、`regs` の汎用レジスタをその値、EIP を `target` にして方向のフラグを消し、スレッドを続ける。置けなければプロセスを例外の番号で終える
    /// - 変える: env, self.core
    /// - 失敗: 変えうる env, self.core — スタックかスレッド環境へ書いた後で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, u32, &Block, u32, (&[u32], &[(Reg, u32)])) -> Result<(), End>)]
    pub(super) fn enter_guest(&mut self, env: &mut Env<'_>, thread: ThreadId, at: u32, block: &Block, target: u32, (args, regs): (&[u32], &[(Reg, u32)])) -> Result<(), End> {
        let count = u32::try_from(args.len()).map_err(|_| state("引数の数"))?;
        let esp = at.wrapping_sub(count.wrapping_mul(4));
        let words: Vec<u8> = crate::guest::le_bytes(args);
        let record_at = block.record;
        let pieces: [(u32, &[u8]); 2] = [(at, &block.bytes(at)), (esp, words.as_slice())];
        if abi::write_pieces(self.core.process, env, &pieces).or_fault()?.is_err() {
            let read = abi::read_value::<[u8; 80]>(self.core.process, env, Va::new(record_at)).or_fault()?;
            let record = read.map(|bytes| ExceptionRecord::from_bytes(&bytes)).map_err(|_| state("配送の記録を読めない"))?;
            return self.terminate(env, record);
        }
        let cpu = &mut self.core.threads.get_mut(&thread).ok_or(state("スレッドの状態が無い"))?.cpu;
        for &(reg, value) in regs {
            cpu.set_reg(reg, value);
        }
        cpu.set_reg(Reg::Esp, esp);
        cpu.eip = target;
        cpu.flags = sake_cpu::Flags::from_bits(cpu.flags.bits() & !sake_cpu::Flags::DF);
        env.kernel.continue_thread(thread)?;
        Ok(())
    }

    /// `context` の CONTEXT でスレッドを続ける (NtContinue)。読めなければアクセス違反で終える。拡張の部分の
    /// MXCSR に予約のビットが立っていれば、その CONTEXT のまま、アドレス 0xFFFFFFFF の読みのアクセス違反を
    /// 配る (例外のアドレスは CONTEXT の EIP でなく、配送の境界の入口。guest/sse.golden の xm.resume_reserved)。
    ///
    /// # 契約
    /// - 拒む: スレッドの状態が無い、境界の入口が尽きた、またはスレッドを続けられずプロセスも終えられなければ `End`
    /// - 後: CONTEXT の ContextFlags の部分をスレッドへ読み戻して続ける。読めなければプロセスを STATUS_ACCESS_VIOLATION で終える。MXCSR の予約のビットが立っていれば、同じ CONTEXT でアクセス違反を配る @test(sake::guests seh::the_default_host_matches_windows) @test(sake::guests sse::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — スタックかスレッド環境へ書いた後で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, u32) -> Result<(), End>)]
    pub(super) fn continue_from(&mut self, env: &mut Env<'_>, thread: ThreadId, context: u32) -> Result<(), End> {
        let read = abi::read_value::<[u8; 716]>(self.core.process, env, Va::new(context)).or_fault()?;
        let Ok(bytes) = read else {
            return self.terminate(env, ExceptionRecord::of(violation(context, context, Touch::Read)));
        };
        let cpu = &mut self.core.threads.get_mut(&thread).ok_or(state("スレッドの状態が無い"))?.cpu;
        if decode(cpu, &bytes).is_none() {
            let sp = cpu.reg(Reg::Esp);
            let at = self.gate_of(&GateTarget::ExceptionReturn).ok_or(state("例外の境界の入口が無い"))?;
            return self.dispatch(env, thread, sp, ExceptionRecord::of(violation(at, u32::MAX, Touch::Read)), &bytes);
        }
        env.kernel.continue_thread(thread)?;
        Ok(())
    }

    /// ハンドラか未処理の例外の関数が境界の入口 EXCEPTION_RETURN へ戻った: 入れ子の登録を外し、答え (EAX) で次を決める。
    /// 配送の状態は、戻った ESP の上 (cdecl のハンドラは 16、cdecl の関数は 4 バイト上、stdcall はちょうど) で探す。
    ///
    /// # 契約
    /// - 拒む: スレッドの状態が無い、スレッド環境を読み書きできない、またはスレッドを続けられずプロセスも終えられなければ `End`
    /// - 後: 配送の状態が無ければアクセス違反を上げる。例外のハンドラの答えなら RtlDispatchException の扱い、未処理の例外の関数の答えなら底の扱い ([`Windows::filter_returned`])、巻き戻しのハンドラの答えなら巻き戻しを続ける @test(sake::guests seh::the_default_host_matches_windows) @test(sake::guests sehunhandled::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — スタックかスレッド環境へ書いた後で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, u32) -> Result<(), End>)]
    pub(in crate::win) fn exception_returned(&mut self, env: &mut Env<'_>, thread: ThreadId, gate: u32) -> Result<(), End> {
        let cpu = self.core.threads.get(&thread).ok_or(state("スレッドの状態が無い"))?.cpu;
        let esp = cpu.reg(Reg::Esp);
        let mut found = None;
        for at in [esp.wrapping_add(16), esp.wrapping_add(4), esp] {
            let read = abi::read_value::<[u8; 88]>(self.core.process, env, Va::new(at)).or_fault()?;
            if let Ok(bytes) = read
                && let Some(block) = Block::from_bytes(&bytes, at)
            {
                found = Some((at, block));
                break;
            }
        }
        let Some((at, block)) = found else {
            return self.raise(env, thread, violation(gate, gate, Touch::Execute));
        };
        if matches!(block.stage, Stage::Handler | Stage::Filter) {
            let [head, _, _] = block.frame;
            self.set_exception_list(env, thread, head)?;
        }
        let read = abi::read_value::<[u8; 80]>(self.core.process, env, Va::new(block.record)).or_fault()?;
        let record = read.map(|bytes| ExceptionRecord::from_bytes(&bytes)).map_err(|_| state("配送の記録を読めない"))?;
        let disposition = Disposition::of(cpu.reg(Reg::Eax));
        match (block.kind, block.stage) {
            (Kind::Exception, Stage::Handler) => {
                let limits = self.stack_limits(env, thread)?;
                let next = self.registration(env, block.current, limits)?.map_or(NO_HANDLER, |[next, _, _]| next);
                let (mut block, mut record) = (block, record);
                let after = after_exception(&mut block, &mut record, disposition, next);
                self.save_block(env, at, &block, record.flags)?;
                self.finish(env, thread, at, block, record, after)
            }
            (Kind::Exception | Kind::Called, Stage::Filter) => self.filter_returned(env, thread, at, block, record, cpu.reg(Reg::Eax)),
            (Kind::Unwind | Kind::Final, Stage::Handler) => self.unwind_returned(env, thread, at, block, record, disposition),
            (Kind::Unwind | Kind::Final, Stage::Filter) => Err(state("巻き戻しが未処理の例外の関数を呼んだ")),
            (Kind::Fatal, Stage::Handler | Stage::Filter) => Err(state("続けられない失敗の知らせが連なりへ進んだ")),
            (Kind::Called, Stage::Handler) => Err(state("底のハンドラの呼び出しがハンドラを呼んだ")),
            (Kind::WideText | Kind::AnsiText, Stage::Handler | Stage::Filter) => Err(state("文字列の例外が連なりのハンドラを呼んだ")),
            (_, Stage::Vectored) => self.vectored_returned(env, thread, at, block, record, cpu.reg(Reg::Eax)),
            (_, Stage::Continuing) => self.continuing_returned(env, thread, at, block, cpu.reg(Reg::Eax)),
        }
    }

    /// ゲストが入れ子の登録のハンドラを直接呼んだ (cdecl): 答えを EAX に、配送の文脈を書いて戻る。
    ///
    /// # 契約
    /// - 拒む: スレッドの状態が無い、またはスレッドを続けられなければ `End`
    /// - 後: 引数の記録のフラグと登録の三つ目の語から答えを決め、配送の文脈を書き、EAX を答えにして戻り先へ戻る。引数を読めなければアクセス違反 @test(sake::guests seh::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — スタックかスレッド環境へ書いた後で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, u32, Nested) -> Result<(), End>)]
    pub(in crate::win) fn nested_called(&mut self, env: &mut Env<'_>, thread: ThreadId, gate: u32, nested: Nested) -> Result<(), End> {
        let cpu = self.core.threads.get(&thread).ok_or(state("スレッドの状態が無い"))?.cpu;
        let esp = cpu.reg(Reg::Esp);
        let read = abi::read_value::<[u8; 20]>(self.core.process, env, Va::new(esp)).or_fault()?;
        let Ok(bytes) = read else {
            return self.raise(env, thread, violation(gate, esp, Touch::Read));
        };
        let [ret, record, frame, _, dispatcher]: [u32; 5] = bytes_words(&bytes);
        let fields = nested_fields(self.core.process, env, record, frame)?;
        let Ok((flags, establisher)) = fields else {
            return self.raise(env, thread, violation(gate, record, Touch::Read));
        };
        let (disposition, written) = nested.answer(flags, establisher);
        if let Some(value) = written
            && let Err(fault) = abi::write_u32(self.core.process, env, Va::new(dispatcher), value).or_fault()?
        {
            return self.raise(env, thread, access_violation(gate, fault));
        }
        let value = match disposition {
            Disposition::ContinueExecution => 0,
            Disposition::ContinueSearch => 1,
            Disposition::Nested => 2,
            Disposition::Collided => 3,
            Disposition::Invalid => 4,
        };
        self.resume(env, thread, Frame { ret, esp: esp.wrapping_add(4) }, value)
    }
}
