//! スレッドとプロセスの終わらせ方。

use sake_kernel32_core::thread::fls::Cleanup;
use sake_kernel32_core::thread::fls::freeing::Pending;

use super::*;

impl Windows {
    /// スレッドを `code` で終える。プロセスの最後のスレッドなら [`Windows::exit_process`]。FLS の後始末の関数を番号の順に呼び
    /// (ローダの錠を待たない、guest/loaderlock.golden の held.fls_cleaned)、錠に入ってから、知らせる関数があれば DLL_THREAD_DETACH で
    /// 呼んで終わる (Windows 実機の順、guest/flsexit.golden)。
    ///
    /// # 契約
    /// - 前: `thread` は動いているスレッド @caller
    /// - 拒む: 知らせる関数の表を読めないか、カーネルがスレッドを終えられなければ失敗
    /// - 後: 他にスレッドが無ければプロセスを `code` で終える @test(sake::guests entryret::the_default_host_matches_windows)。あればスレッドの FLS の欄とエラーの情報を外す。後始末 (FLS の次に情報の Release) があれば最初を呼ぶ `Reply::Call`。無ければ [`Windows::end_cleaned`] @test(sake::guests loaderlock::the_default_host_matches_windows) @test(sake::guests flsexit::the_default_host_matches_windows) @test(sake::guests threadexit::the_default_host_matches_windows)
    /// - 失敗: 変えうる env, self — FLS の欄を外した後で止まる
    #[flux_rs::spec(fn(&mut Self, &mut Loans, &mut Env, ThreadId, u32) -> Result<Reply, End>)]
    pub(crate) fn end_thread(&mut self, loans: &mut Loans<'_>, env: &mut Env<'_>, thread: ThreadId, code: u32) -> Result<Reply, End> {
        if self.core.threads.len() <= 1 {
            return self.exit_process(loans, env, thread, code);
        }
        let mut pending = self.own.kernel32.fls.thread_ends(thread);
        pending.extend(self.held_error_info(env, thread)?);
        if let Some(reply) = super::super::kernel32::fls::cleanups(Pending::new(pending), Ending::Thread(code)) {
            return Ok(reply);
        }
        self.end_cleaned(loans, env, thread, code)
    }

    /// 終わるスレッド `thread` が持つエラーの情報 (oleaut32 の SetErrorInfo) の Release。COM を初期化していないスレッドの情報は、Release せずに
    /// 忘れる (guest/errgive.golden)。
    ///
    /// # 契約
    /// - 拒む: 情報の関数の表を読めなければ `End`
    /// - 後: 情報の覚えは無い。Release する情報があれば、その関数と情報 @test(sake::guests errgive::the_default_host_matches_windows) @test(sake::guests errorder::the_default_host_matches_windows)
    /// - 失敗: 変えうる env, self — 情報の覚えを消した後で止まる
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId) -> Result<Option<(u32, u64)>, End>)]
    fn held_error_info(&mut self, env: &mut Env<'_>, thread: ThreadId) -> Result<Option<Cleanup>, End> {
        let Some(object) = self.own.ole32.errors.thread_ends(thread) else { return Ok(None) };
        if !self.own.ole32.co_init.initialized(thread) {
            return Ok(None);
        }
        let function = super::super::ole32::errinfo::releaser((self.core.process, self.word()), env, object)?;
        Ok(Some((function, u64::from(object))))
    }

    /// FLS の後始末を終えたスレッドを `code` で終える: ローダの錠に入ってから [`Windows::detach`]。
    ///
    /// # 契約
    /// - 前: `thread` は動いているスレッド @caller
    /// - 拒む: 錠に入れないか、知らせる関数の表を読めないか、カーネルがスレッドを終えられなければ失敗
    /// - 後: 他のスレッドが錠を持っていれば、空くまで待ってからここをやり直す答え。無ければ [`Windows::detach`] の答え @test(sake::guests loaderlock::the_default_host_matches_windows)
    /// - 失敗: 変えうる env, self — 錠に入った後で止まる
    #[flux_rs::spec(fn(&mut Self, &mut Loans, &mut Env, ThreadId, u32) -> Result<Reply, End>)]
    pub(crate) fn end_cleaned(&mut self, loans: &mut Loans<'_>, env: &mut Env<'_>, thread: ThreadId, code: u32) -> Result<Reply, End> {
        if let Some(reply) = self.loader_enter(env, thread, LoaderResume::EndThread(code))? {
            return Ok(reply);
        }
        self.detach(loans, env, thread, Ending::Thread(code))
    }

    /// ExitProcess: Windows と同じく、他のスレッドを終わらせてから、呼んだスレッドの FLS の後始末の関数を番号の順に
    /// 呼び、DLL の初期化の関数と TLS の関数を DLL_PROCESS_DETACH で呼び、`code` で終わる (guest/flsexit.golden)。
    #[flux_rs::spec(fn(&mut Self, &mut Loans, &mut Env, ThreadId, u32) -> Result<Reply, End>)]
    pub(crate) fn exit_process(&mut self, loans: &mut Loans<'_>, env: &mut Env<'_>, thread: ThreadId, code: u32) -> Result<Reply, End> {
        if let Some(reply) = self.loader_enter(env, thread, LoaderResume::Entry)? {
            return Ok(reply);
        }
        let pending = self.own.kernel32.fls.thread_ends(thread);
        if pending.is_empty() && self.ends_quietly(loans, env, TlsReason::ProcessDetach)? {
            env.kernel.exit_process(self.core.process, ExitCode::new(u64::from(code)))?;
            return Ok(Reply::Ended);
        }
        let others: Vec<ThreadId> = self.core.threads.keys().copied().filter(|other| *other != thread).collect();
        for other in others {
            env.kernel.terminate_thread(other, ExitCode::new(u64::from(code)))?;
        }
        match super::super::kernel32::fls::cleanups(Pending::new(pending), Ending::Process(code)) {
            Some(reply) => Ok(reply),
            None => self.detach(loans, env, thread, Ending::Process(code)),
        }
    }

    /// `reason` で終わるときに、呼ぶゲストの関数が無いか。
    ///
    /// # 契約
    /// - 拒む: 知らせる関数を読めなければ `End`
    /// - 後: 知らせる関数 ([`Windows::notices`]) も、プロセスの終わりに葉の DLL が片付けるものも無ければ真 @test(sake::guests acmuser::the_default_host_matches_windows)
    /// - 失敗: 変えうる env, loans — 読むために借りる。ゲストの状態は変えない
    fn ends_quietly(&self, loans: &mut Loans<'_>, env: &mut Env<'_>, reason: TlsReason) -> Result<bool, End> {
        let kept = reason == TlsReason::ProcessDetach && self.departing(loans)?.is_some();
        Ok(!kept && self.notices(env, reason)?.is_empty())
    }

    /// FLS の後始末の後: 知らせる関数があれば DLL_THREAD_DETACH (スレッド) か DLL_PROCESS_DETACH (プロセス) で
    /// 呼んでから終了コードで終える。
    ///
    /// # 契約
    /// - 前: `thread` は動いていて、ローダの錠を持つスレッド @caller
    /// - 拒む: 知らせる関数の表を読めないか、錠を持っていないか、カーネルがスレッドかプロセスを終えられなければ失敗
    /// - 後: 知らせる関数が無ければスレッドかプロセスは終わり `Reply::Ended`。あれば最初の関数を呼ぶ `Reply::Call` (呼び終えたら終わる) @test(sake::guests tls::the_default_host_matches_windows) @test(sake::guests threadexit::the_default_host_matches_windows) @test(sake::guests flsexit::the_default_host_matches_windows)
    /// - 失敗: 変えうる env, self — 知らせる関数の表を読んだ後で、終えられずに止まる
    pub(crate) fn detach(&mut self, loans: &mut Loans<'_>, env: &mut Env<'_>, thread: ThreadId, ending: Ending) -> Result<Reply, End> {
        let (reason, code) = match ending {
            Ending::Thread(code) => (TlsReason::ThreadDetach, code),
            Ending::Process(code) => (TlsReason::ProcessDetach, code),
        };
        if self.ends_quietly(loans, env, reason)? {
            self.loader_leave(env, thread)?;
            match ending {
                Ending::Thread(_) => env.kernel.terminate_thread(thread, ExitCode::new(u64::from(code)))?,
                Ending::Process(_) => env.kernel.exit_process(self.core.process, ExitCode::new(u64::from(code)))?,
            }
            return Ok(Reply::Ended);
        }
        self.notify(loans, env, thread, (reason, 0, After::Exit(code)))
    }
}
