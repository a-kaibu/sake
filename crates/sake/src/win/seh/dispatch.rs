//! 例外の配送 (KiUserExceptionDispatcher と RtlDispatchException): 連なりの登録を内側から確かめて
//! ハンドラを呼び、その答えで続けるか、次へ進むか、プロセスを終える。底の登録は [`super::bottom`]。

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
/// - 前: なし
/// - 後: 答えた登録が入れ子の一番外なら入れ子の印を消す。続けるなら (続けられない例外は STATUS_NONCONTINUABLE_EXCEPTION)、探し続けるなら (スタックが壊れていれば未処理) 次の登録、入れ子なら印を立てて一番外の登録を覚えて次の登録、他の答えは STATUS_INVALID_DISPOSITION @test(the_seh_scenario_matches_windows) @test(each_disposition_leads_where_windows_goes)
/// - 変える: block.nested, record.flags
pub(super) fn after_exception(block: &mut Block, record: &mut Record, disposition: Disposition, next: u32) -> Next {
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
/// - 前: なし
/// - 後: `limit <= reg`、`reg + 8 <= base`、`reg` が 4 の倍数のとき真 @test(each_disposition_leads_where_windows_goes)
pub(super) const fn on_stack(reg: u32, limit: u32, base: u32) -> bool {
    reg >= limit && reg.is_multiple_of(4) && match reg.checked_add(8) {
        Some(end) => end <= base,
        None => false,
    }
}

/// `at` から `bytes` を書く (書けなければその fault)。
///
/// # 契約
/// - 前: なし
/// - 拒む: 書けない番地があれば、その fault
/// - 後: 順に全て書いた
/// - 変える: mem
/// - 失敗: 変えうる mem — 前の部分を書いた後で止まる
pub(super) fn write_all(mem: &mut Memory<'_>, pieces: &[(u32, &[u8])]) -> Result<(), MemFault> {
    for (at, bytes) in pieces {
        mem.write(Va::new(*at), bytes)?;
    }
    Ok(())
}

/// `at` からの `N` バイト。
///
/// # 契約
/// - 前: なし
/// - 拒む: 読めなければ、その fault
/// - 後: `at` からの `N` バイト
/// - 変える: mem
/// - 失敗: 変えうる mem — 読めない理由を覚える
fn read_array<const N: usize>(mem: &mut Memory<'_>, at: u32) -> Result<[u8; N], MemFault> {
    let mut out = [0u8; N];
    mem.read(Va::new(at), &mut out)?;
    Ok(out)
}

/// 入れ子の登録のハンドラの引数から、記録のフラグと登録の三つ目の語 (呼んでいた登録)。
///
/// # 契約
/// - 前: なし
/// - 拒む: 読めなければ、その fault
/// - 後: 記録 `record` のフラグと、登録 `frame` の三つ目の語
/// - 変える: mem
/// - 失敗: 変えうる mem — 読めない理由を覚える
fn nested_fields(mem: &mut Memory<'_>, record: u32, frame: u32) -> Result<(u32, u32), MemFault> {
    let flags = mem.read_u32(Va::new(record).wrapping_add(4))?;
    let establisher = mem.read_u32(Va::new(frame).wrapping_add(8))?;
    Ok((flags, establisher))
}

impl Windows {
    /// ゲストの中で例外が起きた: スレッドのスタックへ CONTEXT と記録を置き、例外ハンドラの連なりへ配る。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 共有の利用者データの例外、スレッドの状態が無い、スレッド環境を読めない、またはスレッドを続けられずプロセスも終えられなければ `End`
    /// - 後: 例外のアドレスを EIP にした CONTEXT と記録を置いて連なりへ配る。どれも処理せず未処理の例外の関数も無ければ、例外を覚えてプロセスを例外の番号で終える @test(sake::seh seh::the_seh_scenario_matches_windows) @test(sake::seh seh::the_unhandled_seh_scenarios_match_windows) @test(the_seh_scenario_matches_windows)
    /// - 変える: env, self.exception, self.threads
    /// - 失敗: 変えうる env, self.exception, self.threads — スタックへ書いた後で止まる @test(an_unmappable_host_failure_stops_the_run)
    pub fn raise(&mut self, env: &mut Env<'_>, thread: ThreadId, exception: Exception) -> Result<(), End> {
        if let Detail::Access(touched) = exception.detail
            && (SHARED_FIRST..=SHARED_LAST).contains(&touched.addr)
        {
            return Err(End::Unsupported(Unsupported::SharedUserData(exception)));
        }
        let cpu = self.threads.get(&thread).ok_or(state("スレッドの状態が無い"))?.cpu;
        self.dispatch(env, thread, cpu.reg(Reg::Esp), Record::of(exception), &encode(&cpu, exception.eip))
    }

    /// スタックの `sp` の下へ CONTEXT `context` と記録 `record` と配送の状態を置き、連なりの先頭から配る。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: スレッドの状態が無い、スレッド環境を読めない、またはスレッドを続けられずプロセスも終えられなければ `End`
    /// - 後: `sp` の下の 4 バイトの境に CONTEXT、その下に記録と配送の状態を置いて連なりの先頭から配る。置けなければ (スタックが尽きた) プロセスを例外の番号で終える @test(the_seh_scenario_matches_windows)
    /// - 変える: env, self.exception, self.threads
    /// - 失敗: 変えうる env, self.exception, self.threads — スタックへ書いた後で止まる
    pub(super) fn dispatch(&mut self, env: &mut Env<'_>, thread: ThreadId, sp: u32, record: Record, context: &[u8; 0x2CC]) -> Result<(), End> {
        let ctx = sp.wrapping_sub(CONTEXT_BYTES) & !3;
        let rec = ctx.wrapping_sub(RECORD_BYTES);
        let at = rec.wrapping_sub(BLOCK_BYTES);
        let block = Block::new(Kind::Exception, rec, ctx, 0);
        let pieces: [(u32, &[u8]); 3] = [(ctx, context.as_slice()), (rec, &record.bytes()), (at, &block.bytes(at))];
        if env.mem(self.process, |mem| write_all(mem, &pieces))?.is_err() {
            return self.terminate(env, record);
        }
        let head = self.exception_list(env, thread)?;
        self.search(env, thread, at, block, record, head)
    }

    /// スレッド環境の例外ハンドラの連なりの先頭 (FS:[0])。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: スレッドの状態が無いかスレッド環境を読めなければ `End`
    /// - 後: スレッド環境の ExceptionList の値
    /// - 変える: env
    /// - 失敗: 変えうる env — 読めない理由を覚える
    pub(super) fn exception_list(&mut self, env: &mut Env<'_>, thread: ThreadId) -> Result<u32, End> {
        let teb = self.threads.get(&thread).ok_or(state("スレッドの状態が無い"))?.teb;
        env.mem(self.process, |mem| mem.read_u32(teb.wrapping_add(TEB_EXCEPTION_LIST)))?.map_err(|_| state("スレッド環境を読めない"))
    }

    /// 例外ハンドラの連なりの先頭 (FS:[0]) を `head` にする。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: スレッドの状態が無いかスレッド環境へ書けなければ `End`
    /// - 後: スレッド環境の ExceptionList が `head`
    /// - 変える: env
    /// - 失敗: 変えうる env — 書いた後で止まる
    pub(super) fn set_exception_list(&mut self, env: &mut Env<'_>, thread: ThreadId, head: u32) -> Result<(), End> {
        let teb = self.threads.get(&thread).ok_or(state("スレッドの状態が無い"))?.teb;
        env.mem(self.process, |mem| mem.write_u32(teb.wrapping_add(TEB_EXCEPTION_LIST), head))?.map_err(|_| state("スレッド環境へ書けない"))
    }

    /// スレッドのスタックの範囲 (StackLimit と StackBase)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: スレッドの状態が無いかスレッド環境を読めなければ `End`
    /// - 後: スレッド環境の StackLimit と StackBase
    /// - 変える: env
    /// - 失敗: 変えうる env — 読めない理由を覚える
    pub(super) fn stack_limits(&mut self, env: &mut Env<'_>, thread: ThreadId) -> Result<(u32, u32), End> {
        let teb = self.threads.get(&thread).ok_or(state("スレッドの状態が無い"))?.teb;
        let read = env.mem(self.process, |mem| read_array::<8>(mem, teb.wrapping_add(TEB_STACK_BASE).get()))?.map_err(|_| state("スレッド環境を読めない"))?;
        let [b0, b1, b2, b3, l0, l1, l2, l3] = read;
        Ok((u32::from_le_bytes([l0, l1, l2, l3]), u32::from_le_bytes([b0, b1, b2, b3])))
    }

    /// 登録 `reg` の次の登録とハンドラと、その後の語 (入れ子の登録の、呼んでいた登録)。スタックの外か
    /// 読めなければ `None`。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: スタックの外、4 バイトの境でない、または二つの語を読めなければ `None`
    /// - 後: 登録の二つの語 (次の登録、ハンドラ) と、三つ目の語 (スタックの外か読めなければ 0。底の登録はスタックの終わりにある) @test(the_unhandled_seh_scenarios_match_windows)
    /// - 変える: env
    /// - 失敗: 何も変えない
    pub(super) fn registration(&mut self, env: &mut Env<'_>, reg: u32, limits: (u32, u32)) -> Result<Option<[u32; 3]>, End> {
        let (limit, base) = limits;
        if !on_stack(reg, limit, base) {
            return Ok(None);
        }
        let read = env.mem(self.process, |mem| read_array::<8>(mem, reg))?;
        let Ok(bytes) = read else { return Ok(None) };
        let [next, handler]: [u32; 2] = bytes_words(&bytes);
        let third = reg.wrapping_add(8);
        let establisher = if on_stack(third, limit, base.saturating_add(4)) {
            env.mem(self.process, |mem| mem.read_u32(Va::new(third)))?.unwrap_or(0)
        } else {
            0
        };
        Ok(Some([next, handler, establisher]))
    }

    /// ハンドラ `handler` を呼んでよいか (RtlIsValidHandler): スタックの外で、含むイメージの印
    /// (NO_SEH と SafeSEH の表) が許し、実行できる所。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: メモリを扱えなければ `End`
    /// - 後: スタックの範囲の外で、含むイメージがあればその印が許し、実行を許すページなら真 @test(the_unhandled_seh_scenarios_match_windows)
    /// - 変える: env
    /// - 失敗: 何も変えない
    pub(super) fn valid_handler(&mut self, env: &mut Env<'_>, handler: u32, limits: (u32, u32)) -> Result<bool, End> {
        let (limit, base) = limits;
        if (limit..base).contains(&handler) {
            return Ok(false);
        }
        if self.nested_of(handler).is_some() || handler == self.bottom_gate() {
            return Ok(true);
        }
        if !self.image_allows(handler) {
            return Ok(false);
        }
        Ok(env.mem(self.process, |mem| mem.probe(Va::new(handler), 1, sake_cpu::exec::Access::Execute))?.is_ok())
    }

    /// 配送の記録のフラグと状態を書き戻す。記録の他の欄は書かない (Windows 実機も配る間に書き換えるのはフラグだけ。
    /// 渡された記録が読めて書けない所なら、書き足す前に access violation にしてある)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 書けなければ `End` (置いた所か、フラグを書けると確かめた記録なので書ける)
    /// - 後: 記録のフラグを `block.record + 4`、状態を `at` に書いた
    /// - 変える: env
    /// - 失敗: 変えうる env — 書いた後で止まる
    pub(super) fn save_block(&mut self, env: &mut Env<'_>, at: u32, block: &Block, record: &Record) -> Result<(), End> {
        let pieces: [(u32, &[u8]); 2] = [(block.record.wrapping_add(4), &record.flags.to_le_bytes()), (at, &block.bytes(at))];
        env.mem(self.process, |mem| write_all(mem, &pieces))?.map_err(|_| state("配送の状態へ書けない"))
    }

    /// 登録 `reg` から連なりを探す。入れ子の登録はその場で答え、他の登録はハンドラを呼ぶ。
    ///
    /// # 契約
    /// - 前: `at` は `block` を置いた所 @caller
    /// - 拒む: スレッドの状態が無い、スレッド環境を読めない、またはスレッドを続けられずプロセスも終えられなければ `End`
    /// - 後: 連なりの終わり、スタックの外の登録、または呼べないハンドラなら (底に届かない) プロセスを例外の番号で終える。底の登録は底の扱い、入れ子の登録はその答えで進み、他はそのハンドラを呼ぶ @test(the_seh_scenario_matches_windows) @test(the_unhandled_seh_scenarios_match_windows)
    /// - 変える: env, self.exception, self.threads
    /// - 失敗: 変えうる env, self.exception, self.threads — 配送の状態を書いた後で止まる
    fn search(&mut self, env: &mut Env<'_>, thread: ThreadId, at: u32, block: Block, record: Record, start: u32) -> Result<(), End> {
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
            if handler == self.bottom_gate() {
                self.save_block(env, at, &block, &record)?;
                return self.bottom(env, thread, at, block);
            }
            let Some(nested) = self.nested_of(handler) else {
                self.save_block(env, at, &block, &record)?;
                return self.call_handler(env, thread, at, block, handler, Nested::Exception);
            };
            let (disposition, written) = nested.answer(record.flags, establisher);
            block.dispatcher = written.unwrap_or(block.dispatcher);
            match after_exception(&mut block, &mut record, disposition, next) {
                Next::Search(following) => reg = following,
                other @ (Next::Continue | Next::Unhandled | Next::Raise(_)) => {
                    self.save_block(env, at, &block, &record)?;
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
    /// - 変える: env, self.exception, self.threads
    /// - 失敗: 変えうる env, self.exception, self.threads — スタックかスレッド環境へ書いた後で止まる
    fn finish(&mut self, env: &mut Env<'_>, thread: ThreadId, at: u32, block: Block, record: Record, next: Next) -> Result<(), End> {
        match next {
            Next::Search(reg) => self.search(env, thread, at, block, record, reg),
            Next::Continue => self.continue_from(env, thread, block.context),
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
    /// - 後: 番号 `code`、続けられない印、元の記録を指し、元のアドレスの記録を新しく配る @test(the_seh_scenario_matches_windows)
    /// - 変える: env, self.exception, self.threads
    /// - 失敗: 変えうる env, self.exception, self.threads — スタックかスレッド環境へ書いた後で止まる
    pub(super) fn raise_nested(&mut self, env: &mut Env<'_>, thread: ThreadId, at: u32, block: &Block, record: &Record, code: u32) -> Result<(), End> {
        let context = env.mem(self.process, |mem| read_array::<0x2CC>(mem, block.context))?.map_err(|_| state("配送の CONTEXT を読めない"))?;
        let raised = Record::plain(code, EXCEPTION_NONCONTINUABLE, block.record, record.address);
        self.dispatch(env, thread, at, raised, &context)
    }

    /// 登録のハンドラ (または未処理の例外の関数) を呼ぶ前に、入れ子の登録を連なりへ積む。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: スレッド環境を読み書きできなければ `End`
    /// - 後: `block.frame` が (今の先頭、`nested` の入れ子の登録のハンドラ、`establisher`) で、連なりの先頭がその登録
    /// - 変える: block.frame, env
    /// - 失敗: 変えうる env — 書いた後で止まる
    pub(super) fn push_nested(&mut self, env: &mut Env<'_>, thread: ThreadId, at: u32, block: &mut Block, nested: Nested, establisher: u32) -> Result<(), End> {
        let head = self.exception_list(env, thread)?;
        block.frame = [head, self.nested_gate(nested), establisher];
        self.set_exception_list(env, thread, at.wrapping_add(BLOCK_FRAME))
    }

    /// 登録 `block.current` のハンドラ `handler` を cdecl で `(記録, 登録, CONTEXT, 配送の文脈)` を渡して呼ぶ。
    /// 戻り先は境界の入口 EXCEPTION_RETURN。
    ///
    /// # 契約
    /// - 前: `at` は `block` を置いた所 @caller
    /// - 拒む: スレッドの状態が無い、スレッド環境を読み書きできない、またはスレッドを続けられずプロセスも終えられなければ `End`
    /// - 後: 入れ子の登録を積み、配送の状態の下に戻り先と四つの引数を置いて、方向のフラグを消してハンドラへ移る。置けなければプロセスを例外の番号で終える @test(the_seh_scenario_matches_windows)
    /// - 変える: env, self.exception, self.threads
    /// - 失敗: 変えうる env, self.exception, self.threads — スタックかスレッド環境へ書いた後で止まる
    pub(super) fn call_handler(&mut self, env: &mut Env<'_>, thread: ThreadId, at: u32, block: Block, handler: u32, nested: Nested) -> Result<(), End> {
        let mut block = block;
        block.stage = Stage::Handler;
        let establisher = block.current;
        self.push_nested(env, thread, at, &mut block, nested, establisher)?;
        let args = [self.exception_return_gate(), block.record, block.current, block.context, at.wrapping_add(BLOCK_DISPATCHER)];
        self.enter_guest(env, thread, at, &block, handler, &args)
    }

    /// 配送の状態を書き、その下に `args` (戻り先と引数) を置いて `target` へ移る。
    ///
    /// # 契約
    /// - 前: `at` は `block` を置いた所 @caller
    /// - 拒む: スレッドの状態が無い、またはスレッドを続けられずプロセスも終えられなければ `End`
    /// - 後: 状態を書き、ESP を置いた戻り先、EIP を `target` にして方向のフラグを消し、スレッドを続ける。置けなければプロセスを例外の番号で終える
    /// - 変える: env, self.exception, self.threads
    /// - 失敗: 変えうる env, self.exception, self.threads — スタックかスレッド環境へ書いた後で止まる
    pub(super) fn enter_guest(&mut self, env: &mut Env<'_>, thread: ThreadId, at: u32, block: &Block, target: u32, args: &[u32]) -> Result<(), End> {
        let count = u32::try_from(args.len()).map_err(|_| state("引数の数"))?;
        let esp = at.wrapping_sub(count.wrapping_mul(4));
        let words: Vec<u8> = args.iter().flat_map(|arg| arg.to_le_bytes()).collect();
        let record_at = block.record;
        let pieces: [(u32, &[u8]); 2] = [(at, &block.bytes(at)), (esp, words.as_slice())];
        if env.mem(self.process, |mem| write_all(mem, &pieces))?.is_err() {
            let read = env.mem(self.process, |mem| read_array::<80>(mem, record_at))?;
            let record = read.map(|bytes| Record::from_bytes(&bytes)).map_err(|_| state("配送の記録を読めない"))?;
            return self.terminate(env, record);
        }
        let cpu = &mut self.threads.get_mut(&thread).ok_or(state("スレッドの状態が無い"))?.cpu;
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
    /// - 前: なし
    /// - 拒む: スレッドの状態が無い、境界の入口が尽きた、またはスレッドを続けられずプロセスも終えられなければ `End`
    /// - 後: CONTEXT の ContextFlags の部分をスレッドへ読み戻して続ける。読めなければプロセスを STATUS_ACCESS_VIOLATION で終える。MXCSR の予約のビットが立っていれば、同じ CONTEXT でアクセス違反を配る @test(the_seh_scenario_matches_windows) @test(sake::sse sse::the_default_host_matches_windows)
    /// - 変える: env, self.exception, self.threads
    /// - 失敗: 変えうる env, self.exception, self.threads — スタックかスレッド環境へ書いた後で止まる
    pub(super) fn continue_from(&mut self, env: &mut Env<'_>, thread: ThreadId, context: u32) -> Result<(), End> {
        let read = env.mem(self.process, |mem| read_array::<0x2CC>(mem, context))?;
        let Ok(bytes) = read else {
            return self.terminate(env, Record::of(violation(context, context, Touch::Read)));
        };
        let cpu = &mut self.threads.get_mut(&thread).ok_or(state("スレッドの状態が無い"))?.cpu;
        if decode(cpu, &bytes).is_none() {
            let sp = cpu.reg(Reg::Esp);
            let at = self.gate_of(&GateTarget::ExceptionReturn).ok_or(state("例外の境界の入口が無い"))?;
            return self.dispatch(env, thread, sp, Record::of(violation(at, u32::MAX, Touch::Read)), &bytes);
        }
        env.kernel.continue_thread(thread)?;
        Ok(())
    }

    /// ハンドラか未処理の例外の関数が境界の入口 EXCEPTION_RETURN へ戻った: 入れ子の登録を外し、答え (EAX) で次を決める。
    /// 配送の状態は、戻った ESP の上 (cdecl のハンドラは 16、cdecl の関数は 4 バイト上、stdcall はちょうど) で探す。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: スレッドの状態が無い、スレッド環境を読み書きできない、またはスレッドを続けられずプロセスも終えられなければ `End`
    /// - 後: 配送の状態が無ければアクセス違反を上げる。例外のハンドラの答えなら RtlDispatchException の扱い、未処理の例外の関数の答えなら底の扱い ([`Windows::filter_returned`])、巻き戻しのハンドラの答えなら巻き戻しを続ける @test(the_seh_scenario_matches_windows) @test(the_unhandled_seh_scenarios_match_windows)
    /// - 変える: env, self.exception, self.threads
    /// - 失敗: 変えうる env, self.exception, self.threads — スタックかスレッド環境へ書いた後で止まる
    pub(in crate::win) fn exception_returned(&mut self, env: &mut Env<'_>, thread: ThreadId, gate: u32) -> Result<(), End> {
        let cpu = self.threads.get(&thread).ok_or(state("スレッドの状態が無い"))?.cpu;
        let esp = cpu.reg(Reg::Esp);
        let mut found = None;
        for at in [esp.wrapping_add(16), esp.wrapping_add(4), esp] {
            let read = env.mem(self.process, |mem| read_array::<60>(mem, at))?;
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
        let [head, _, _] = block.frame;
        self.set_exception_list(env, thread, head)?;
        let read = env.mem(self.process, |mem| read_array::<80>(mem, block.record))?;
        let record = read.map(|bytes| Record::from_bytes(&bytes)).map_err(|_| state("配送の記録を読めない"))?;
        let disposition = Disposition::of(cpu.reg(Reg::Eax));
        match (block.kind, block.stage) {
            (Kind::Exception, Stage::Handler) => {
                let limits = self.stack_limits(env, thread)?;
                let next = self.registration(env, block.current, limits)?.map_or(NO_HANDLER, |[next, _, _]| next);
                let (mut block, mut record) = (block, record);
                let after = after_exception(&mut block, &mut record, disposition, next);
                self.save_block(env, at, &block, &record)?;
                self.finish(env, thread, at, block, record, after)
            }
            (Kind::Exception | Kind::Called, Stage::Filter) => self.filter_returned(env, thread, at, block, record, cpu.reg(Reg::Eax)),
            (Kind::Unwind | Kind::Final, Stage::Handler) => self.unwind_returned(env, thread, at, block, record, disposition),
            (Kind::Unwind | Kind::Final, Stage::Filter) => Err(state("巻き戻しが未処理の例外の関数を呼んだ")),
            (Kind::Called, Stage::Handler) => Err(state("底のハンドラの呼び出しがハンドラを呼んだ")),
        }
    }

    /// ゲストが入れ子の登録のハンドラを直接呼んだ (cdecl): 答えを EAX に、配送の文脈を書いて戻る。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: スレッドの状態が無い、またはスレッドを続けられなければ `End`
    /// - 後: 引数の記録のフラグと登録の三つ目の語から答えを決め、配送の文脈を書き、EAX を答えにして戻り先へ戻る。引数を読めなければアクセス違反 @test(the_seh_scenario_matches_windows)
    /// - 変える: env, self.exception, self.threads
    /// - 失敗: 変えうる env, self.exception, self.threads — スタックかスレッド環境へ書いた後で止まる
    pub(in crate::win) fn nested_called(&mut self, env: &mut Env<'_>, thread: ThreadId, gate: u32, nested: Nested) -> Result<(), End> {
        let cpu = self.threads.get(&thread).ok_or(state("スレッドの状態が無い"))?.cpu;
        let esp = cpu.reg(Reg::Esp);
        let read = env.mem(self.process, |mem| read_array::<20>(mem, esp))?;
        let Ok(bytes) = read else {
            return self.raise(env, thread, violation(gate, esp, Touch::Read));
        };
        let [ret, record, frame, _, dispatcher]: [u32; 5] = bytes_words(&bytes);
        let fields = env.mem(self.process, |mem| nested_fields(mem, record, frame))?;
        let Ok((flags, establisher)) = fields else {
            return self.raise(env, thread, violation(gate, record, Touch::Read));
        };
        let (disposition, written) = nested.answer(flags, establisher);
        if let Some(value) = written
            && let Err(fault) = env.mem(self.process, |mem| mem.write_u32(Va::new(dispatcher), value))?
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
