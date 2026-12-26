//! 連なりの底の登録 (Windows の RtlUserThreadStart の __except と UnhandledExceptionFilter): 配送が
//! 底に着くと未処理の例外の関数 (SetUnhandledExceptionFilter) を `(EXCEPTION_POINTERS)` で呼び
//! (stdcall)、負の答え (EXCEPTION_CONTINUE_EXECUTION) なら続け、他の答えか関数が無ければ底まで
//! 巻き戻して (RtlUnwind(底, NULL, NULL, 0)、内側のハンドラが STATUS_UNWIND と EXCEPTION_UNWINDING
//! で呼ばれる) プロセスを例外の番号で終える (guest/sehunhandled.golden、guest/sehsearch.golden)。

use crate::win::abi::{self, Guest};

use super::*;

/// 未処理の例外の関数の答えの後。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Verdict {
    /// CONTEXT で続ける (EXCEPTION_CONTINUE_EXECUTION などの負の値)。
    Continue,
    /// 底まで巻き戻して終える (EXCEPTION_EXECUTE_HANDLER。EXCEPTION_CONTINUE_SEARCH も既定の扱いの後で同じ)。
    Final,
}

/// 未処理の例外の関数の答え `value` の後 (__except の式の値の扱い)。
///
/// # 契約
/// - 後: 負 (最上位のビットが 1) なら続け、他は底まで巻き戻して終える @test(each_disposition_leads_where_windows_goes)
///
/// 篩型で絞らない: 語はどの値でも (ゲストとの間で移すだけ)
pub(super) const fn verdict(value: u32) -> Verdict {
    if value & 0x8000_0000 != 0 { Verdict::Continue } else { Verdict::Final }
}

impl Windows {
    /// 配送が底の登録 `block.current` に着いた: 未処理の例外の関数があれば入れ子の登録を積んで呼び、
    /// 無ければ底まで巻き戻す。
    ///
    /// # 契約
    /// - 前: `at` は `block` を置いた所 @caller
    /// - 拒む: スレッドの状態が無い、スレッド環境を読み書きできない、またはスレッドを続けられずプロセスも終えられなければ `End`
    /// - 後: 関数があれば入れ子の登録を積み、戻り先と EXCEPTION_POINTERS を置いて関数へ移る。無ければ底まで巻き戻す @test(sake::guests sehunhandled::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — スタックかスレッド環境へ書いた後で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, u32, Block) -> Result<(), End>)]
    pub(super) fn bottom(&mut self, env: &mut Env<'_>, thread: ThreadId, at: u32, block: Block) -> Result<(), End> {
        // x64 のプログラムの関数は x64 の呼び出し規約なので、32 ビットの配送からは呼ばず、[`Windows::terminate`] が例外の名前を持って止める。
        if self.own.kernel32.top_filter == 0 || self.is_wide() {
            return self.final_unwind(env, thread, at, block);
        }
        let mut block = block;
        block.stage = Stage::Filter;
        let establisher = block.current;
        self.push_nested(env, thread, at, &mut block, Nested::Exception, establisher)?;
        let args = [Self::exception_return_gate(), at.wrapping_add(BLOCK_POINTERS)];
        let filter = self.own.kernel32.top_filter;
        self.enter_guest(env, thread, at, &block, filter, (&args, &[]))
    }

    /// 未処理の例外の関数が `value` を答えた。
    ///
    /// # 契約
    /// - 前: `at` は `block` を置いた所 @caller
    /// - 拒む: スレッドの状態が無い、スレッド環境を読み書きできない、またはスレッドを続けられずプロセスも終えられなければ `End`
    /// - 後: 続けるなら、配送からは CONTEXT で続け (続けられない例外は STATUS_NONCONTINUABLE_EXCEPTION を上げ)、ゲストが底のハンドラを呼んだのなら ExceptionContinueExecution で呼び出し元へ戻る。他は底まで巻き戻す @test(sake::guests seh::the_default_host_matches_windows) @test(sake::guests sehunhandled::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — スタックかスレッド環境へ書いた後で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, u32, Block, ExceptionRecord, u32) -> Result<(), End>)]
    pub(super) fn filter_returned(&mut self, env: &mut Env<'_>, thread: ThreadId, at: u32, block: Block, record: ExceptionRecord, value: u32) -> Result<(), End> {
        match (verdict(value), block.kind) {
            (Verdict::Continue, Kind::Called) => self.resume(env, thread, Frame { ret: block.target, esp: block.origin }, 0),
            (Verdict::Continue, Kind::Exception | Kind::Unwind | Kind::Final | Kind::WideText | Kind::AnsiText | Kind::Fatal | Kind::Guard) if record.flags & EXCEPTION_NONCONTINUABLE != 0 => {
                self.raise_nested(env, thread, at, &block, &record, STATUS_NONCONTINUABLE_EXCEPTION)
            }
            (Verdict::Continue, Kind::Exception | Kind::Unwind | Kind::Final | Kind::WideText | Kind::AnsiText | Kind::Fatal | Kind::Guard) => self.continue_through(env, thread, at, block),
            (Verdict::Final, _) => self.final_unwind(env, thread, at, block),
        }
    }

    /// 底の登録 `block.current` まで巻き戻す (STATUS_UNWIND の記録を作る)。着いたら元の例外の番号で終える。
    ///
    /// # 契約
    /// - 前: `at` は `block` を置いた所 @caller
    /// - 拒む: スレッドの状態が無い、スレッド環境を読み書きできない、またはスレッドを続けられずプロセスも終えられなければ `End`
    /// - 後: 配送の状態の下に巻き戻しの記録 (STATUS_UNWIND、EXCEPTION_UNWINDING) と状態を置き、連なりの先頭から底まで巻き戻す。置けなければ元の例外の番号で終える @test(sake::guests sehunhandled::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — スタックかスレッド環境へ書いた後で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, u32, Block) -> Result<(), End>)]
    fn final_unwind(&mut self, env: &mut Env<'_>, thread: ThreadId, at: u32, block: Block) -> Result<(), End> {
        let local = at.wrapping_sub(RECORD_BYTES);
        let below = local.wrapping_sub(BLOCK_BYTES);
        let record = ExceptionRecord::plain(STATUS_UNWIND, EXCEPTION_UNWINDING, 0, Self::bottom_gate());
        let mut unwind = Block::new(Kind::Final, local, block.context, block.current);
        unwind.origin = block.record;
        let pieces: [(u32, &[u8]); 2] = [(local, &record.bytes()), (below, &unwind.bytes(below))];
        if abi::write_pieces(self.core.process, env, &pieces).or_fault()?.is_err() {
            return self.final_arrived(env, unwind);
        }
        let head = self.exception_list(env, thread)?;
        self.unwind_from(env, thread, below, unwind, record, head)
    }

    /// 底まで巻き戻した: 元の例外を覚えて、その番号でプロセスを終える。
    ///
    /// # 契約
    /// - 前: `block` は底の巻き戻し @caller
    /// - 拒む: 元の記録を読めない、またはプロセスを終えられなければ `End`
    /// - 後: 元の記録の例外を覚え、プロセスをその番号で終える @test(sake::guests sehunhandled::the_default_host_matches_windows)
    /// - 変える: env, self.core
    /// - 失敗: 変えうる self.core — 例外を覚えた後でプロセスを終えられずに止まる
    pub(super) fn final_arrived(&mut self, env: &mut Env<'_>, block: Block) -> Result<(), End> {
        let mut bytes = [0u8; 80];
        abi::read_into(self.core.process, env, Va::new(block.origin), &mut bytes).or_fault()?.map_err(|_| state("元の例外の記録を読めない"))?;
        self.terminate(env, ExceptionRecord::from_bytes(&bytes))
    }

    /// ゲストが底のハンドラを直接呼んだ (cdecl の `(記録, 登録, CONTEXT, 配送の文脈)`): 巻き戻しなら
    /// ExceptionContinueSearch で戻り、例外なら配送が底に着いたのと同じく扱う。
    ///
    /// # 契約
    /// - 拒む: スレッドの状態が無い、スレッド環境を読み書きできない、またはスレッドを続けられずプロセスも終えられなければ `End`
    /// - 後: 引数を読めなければアクセス違反を上げる。巻き戻しの記録なら 1 を返して戻る。他は ESP の下に配送の状態を置き、底に着いた扱い (関数が続けると答えれば 0 を返して戻る) @test(sake::guests seh::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — スタックかスレッド環境へ書いた後で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, u32) -> Result<(), End>)]
    pub(in crate::win) fn bottom_called(&mut self, env: &mut Env<'_>, thread: ThreadId, gate: u32) -> Result<(), End> {
        let esp = self.core.threads.get(&thread).ok_or(state("スレッドの状態が無い"))?.cpu.reg(Reg::Esp);
        let mut bytes = [0u8; 20];
        if abi::read_into(self.core.process, env, Va::new(esp), &mut bytes).or_fault()?.is_err() {
            return self.raise(env, thread, violation(gate, esp, Touch::Read));
        }
        let [ret, record, frame, context, _]: [u32; 5] = bytes_words(&bytes);
        let Ok(flags) = abi::read_value::<u32>(self.core.process, env, Va::new(record).wrapping_add(4)).or_fault()? else {
            return self.raise(env, thread, violation(gate, record, Touch::Read));
        };
        let after = esp.wrapping_add(4);
        if flags & EXCEPTION_UNWIND != 0 {
            return self.resume(env, thread, Frame { ret, esp: after }, 1);
        }
        let at = esp.wrapping_sub(BLOCK_BYTES);
        let mut block = Block::new(Kind::Called, record, context, ret);
        block.current = frame;
        block.origin = after;
        if abi::write_bytes(self.core.process, env, Va::new(at), &block.bytes(at)).or_fault()?.is_err() {
            return self.raise(env, thread, violation(gate, at, Touch::Write));
        }
        self.bottom(env, thread, at, block)
    }

    /// 例外を覚えて、プロセスを例外の番号で終える。
    ///
    /// # 契約
    /// - 拒む: x64 のプログラムなら `Unsupported::WideException` (x64 のハンドラは関数の表にある) @test(sake::win64 an_exception_in_x64_code_ends_the_process)。プロセスを終えられなければ `End`
    /// - 後: 記録の例外を覚え、プロセスをその番号で終える @test(sake::guests sehunhandled::the_default_host_matches_windows)
    /// - 変える: env, self.core
    /// - 失敗: 変えうる self.core — 例外を覚えた後でプロセスを終えられずに止まる @test(an_unmappable_host_failure_stops_the_run)
    pub(super) fn terminate(&mut self, env: &mut Env<'_>, record: ExceptionRecord) -> Result<(), End> {
        if self.is_wide() {
            return Err(End::Unsupported(Unsupported::WideException(record.exception())));
        }
        self.core.exception = Some(record.exception());
        env.kernel.exit_process(self.core.process, ExitCode::new(u64::from(record.code)))?;
        Ok(())
    }
}
