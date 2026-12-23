//! スレッドの作成と、スレッド環境の最後のエラー。

use crate::guest::PageLen;
use crate::win::abi::{self, Guest};
use super::*;
use crate::win::word::Word;
use crate::win::callback::{After, Arg, Callback, Ending, FlsCleanup, FlsDone, Then};

#[cfg(kani)]
mod proofs;

/// 32 ビットのスレッドを始めるときの x87 の制御語: 全ての例外を隠し、53 ビットの精度、最も近い値への丸め。
const THREAD_CONTROL: u16 = 0x027F;

/// スタックの底に置く枠のバイト数 (復帰先・引数・例外ハンドラの底の登録)。
pub(super) const FIRST_FRAME: u32 = 16;
/// 開始関数に着いたときの EFLAGS (割り込みの許し・ZF・PF)。
const START_FLAGS: u32 = 0x246;

impl ThreadState {
    /// GetThreadContext に見せるレジスタ。
    ///
    /// Windows のスレッドはシステムの入口 (EAX が開始関数、EBX が引数、EFLAGS が始めの値) から始まる。sake は知らせる関数の無い
    /// スレッドを開始関数から直に始めるので、始めの状態のままのスレッドは、同じ役の知らせの入口にいるものとして見せる。
    ///
    /// # 契約
    /// - 後: 開始関数の始めで EAX も開始関数を指し、ESP がスタックの底のままなら、EIP が知らせの入口で EFLAGS が始めの値、他は今のレジスタ @test(sake::guests suspend::the_default_host_matches_windows)
    pub(super) fn seen(&self) -> Cpu {
        let mut cpu = self.cpu;
        if cpu.eip == self.start && cpu.reg(sake_cpu::Reg::Eax) == self.start && cpu.reg(sake_cpu::Reg::Esp) % GRANULE == GRANULE - FIRST_FRAME {
            cpu.eip = Windows::attach_gate();
        }
        if cpu.eip == Windows::attach_gate() {
            cpu.flags = sake_cpu::Flags::INITIAL;
        }
        cpu
    }
}

impl Windows {
    /// 入口 `gate` から引数 `parameter` で始まる、DLL の通知や時計のスレッド (戻る所の無いスレッド) と、
    /// それを起こす消費する印を作る。winmm と dsound の `needs.rs` が使う。
    ///
    /// # 契約
    /// - 拒む: 資源かスレッドを作れなければ `Limit`。スレッドの記録が無ければ内部の不変条件の違反
    /// - 後: 作って走れるスレッドと、立っていない起こす印 @test(sake::guests mmtimer::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — 印を作った後でスレッドを作る途中で止まる
    ///
    /// 篩型で絞らない: 語はどの値でも (ゲストとの間で移すだけ)
    #[flux_rs::spec(fn(&mut Self, &mut Env, u32, u32) -> Result<(ThreadId, ObjectId), End>)]
    pub(in crate::win) fn start_service(&mut self, env: &mut Env<'_>, gate: u32, parameter: u32) -> Result<(ThreadId, ObjectId), End> {
        /// 通知のスレッドのスタックの大きさ。
        const SERVICE_STACK: PageLen = PageLen::GRANULE;
        let wake = or_limit(env.kernel.create_object(self.core.process, SignalSpec::new(SignalMode::Consume, 1)))?.map_err(End::Limit)?;
        let id = self.spawn(env, Va::new(gate), parameter, SERVICE_STACK, TlsReason::ThreadAttach, Start::Ready)?.map_err(End::Limit)?;
        let thread = self.core.records.thread(id).ok_or(state("通知のスレッドが無い"))?;
        Ok((thread, wake))
    }

    /// スレッドを作り、`start(parameter)` から実行できる状態にする。スレッド ID を返す。実行ファイルに
    /// TLS があれば、スレッドの TLS の内容を置く。知らせる関数 ([`Windows::notices`]) があれば、
    /// スレッドは知らせの入口から始まり、関数を `reason` で呼んでから `start` へ移る。
    ///
    /// # 契約
    /// - 拒む: 資源の上限でない kome の失敗、作りかけを戻せない、またはスタックやスレッド環境を書けなければ `End`。資源が足りなければ `Ok(Err(資源))` で、作りかけを戻す
    /// - 後: スタック、スレッド環境 (と TLS) を置き、`start(parameter)` から (知らせる関数があれば知らせの入口から) 実行できるスレッドを作って、その ID を返す。`begin` が `Start::Suspended` なら停止要求を一つ持って始まる
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — 作りかけを戻す途中か、スタックを書いた後で止まる
    /// - 順序: 領域、通知の資源、スレッドの順に作り、足りなければ逆の順に戻す
    ///
    /// 篩型で絞らない: 語はどの値でも (ゲストとの間で移すだけ)
    #[flux_rs::spec(fn(&mut Self, &mut Env, Va, u32, PageLen, TlsReason, Start) -> Result<Result<u32, Resource>, End>)]
    pub(super) fn spawn(&mut self, env: &mut Env<'_>, start: Va, parameter: u32, stack_len: PageLen, reason: TlsReason, begin: Start) -> Result<Result<u32, Resource>, End> {
        let stack_base = match self.allocate(env, stack_len, super::kernel32::vm::Origin::Stack)? {
            Ok(base) => base,
            Err(resource) => return Ok(Err(resource)),
        };
        let teb = match self.system_page(env)? {
            Ok(teb) => teb,
            Err(resource) => {
                self.release(env, stack_base)?;
                return Ok(Err(resource));
            }
        };
        let undo = |win: &mut Windows, env: &mut Env<'_>| -> Result<(), End> {
            win.release(env, stack_base)?;
            win.release_system_page(env, teb)
        };
        let spec = SignalSpec::new(SignalMode::Consume, 1);
        let io_done = match or_limit(env.kernel.create_object(self.core.process, spec))? {
            Ok(object) => object,
            Err(resource) => {
                undo(self, env)?;
                return Ok(Err(resource));
            }
        };
        let (thread, exit) = match or_limit(env.kernel.create_thread(self.core.process, begin))? {
            Ok(created) => created,
            Err(resource) => {
                env.kernel.release_object(self.core.process, io_done)?;
                undo(self, env)?;
                return Ok(Err(resource));
            }
        };
        // 終了通知の資源は、スレッドのハンドルが残る間も答えられるように保持する。
        // まだ一命令も実行していないスレッドを終わらせる。終了の知らせは捨てる。
        let abandon = |win: &mut Windows, env: &mut Env<'_>| -> Result<(), End> {
            env.kernel.terminate_thread(thread, ExitCode::new(0))?;
            win.core.records.discard(thread);
            env.kernel.release_object(win.core.process, io_done)?;
            undo(win, env)
        };
        if let Err(resource) = or_limit(env.kernel.retain_object(self.core.process, exit))? {
            abandon(self, env)?;
            return Ok(Err(resource));
        }

        let id = self.core.records.mint();
        let top = stack_base.wrapping_add(stack_len.get());
        // 開始関数から見て、復帰先 (境界の入口 0) と引数が積んである。その上に例外ハンドラの連なりの
        // 底の登録 (次は連なりの終わり、ハンドラは底のハンドラ) を置く (guest/seh.golden の initial)。
        let esp = top.wrapping_add(FIRST_FRAME.wrapping_neg());
        let bottom = esp.wrapping_add(8);
        let fields = [
            (TEB_EXCEPTION_LIST, bottom.get()),
            (TEB_STACK_BASE, top.get()),
            (TEB_STACK_LIMIT, stack_base.get()),
            (super::kernel32::fiber::TEB_FIBER, super::kernel32::fiber::NOT_A_FIBER),
            (TEB_SELF, teb.get()),
            (TEB_PROCESS_ID, self.core.pid),
            (TEB_THREAD_ID, id),
            (TEB_PEB, self.core.peb.get()),
            (TEB_LAST_ERROR, 0),
        ];
        let words = fields.map(|(offset, value)| (teb.wrapping_add(offset), value)).into_iter().chain([
            (esp, GATE_FIRST),
            (esp.wrapping_add(4), parameter),
            (bottom, NO_HANDLER),
            (bottom.wrapping_add(4), Self::bottom_gate()),
        ]);
        words
            .into_iter()
            .try_for_each(|(at, value)| abi::write_u32(self.core.process, env, at, value))
            .or_fault()?
            .map_err(|_| state("新しいスレッドの領域へ書けない"))?;

        let tls = match self.core.tls {
            None => None,
            Some(dir) => match self.thread_tls(env, dir, (Word::Narrow, teb.wrapping_add(TEB_TLS_POINTER)))? {
                Ok(block) => Some(block),
                Err(resource) => {
                    env.kernel.release_object(self.core.process, exit)?;
                    abandon(self, env)?;
                    return Ok(Err(resource));
                }
            },
        };
        let (eip, attach) = if self.notices(env, reason)?.is_empty() {
            (start.get(), None)
        } else {
            (Self::attach_gate(), Some((start.get(), reason)))
        };
        let mut cpu = Cpu::new(eip);
        cpu.set_reg(Reg::Esp, esp.get());
        // Windows のスレッドは、EAX に開始関数、EBX に引数を持って始まり、開始関数には ZF と PF の立った EFLAGS で着く
        // (guest/suspend.golden の fresh と spin.context)。
        cpu.set_reg(Reg::Eax, start.get());
        cpu.set_reg(Reg::Ebx, parameter);
        cpu.flags = sake_cpu::Flags::from_bits(START_FLAGS);
        // Windows は 32 ビットのスレッドを、x87 の精度を 53 ビット (double) にして始める
        // (guest/x87.golden の initial.control と thread.control)。
        cpu.fpu.set_control(THREAD_CONTROL);
        cpu.fs_base = teb.get();
        self.core.threads.insert(thread, ThreadState { cpu, id, start: start.get(), teb, stack: stack_base, tls, expansion: None, attach, io_done, pending: None, callbacks: Vec::new() });
        self.core.records.open(id, thread, exit, self.kernel32.settings.habits(), env.host.wall().utc);
        Ok(Ok(id))
    }

    /// スレッドの TLS: 初めの内容 (実行ファイルの今の中身) と 0 の埋め草をページの境から置き、その後に
    /// 指し先の表 (番号 0 が実行ファイル) を語の幅の境に置いて、スレッド環境の欄 `pointer` から指す。置いた領域を返す。
    ///
    /// # 契約
    /// - 前: `dir` は実行ファイルの TLS のディレクトリ @caller
    /// - 拒む: 長さがあふれる、初めの内容を読めない、または領域へ書けなければ `End`。領域を取れなければ `Ok(Err(資源))`
    /// - 後: 初めの内容と 0 の埋め草をページの境から置き、その後の指し先の表 (番号 0 が実行ファイル) をスレッド環境から指して、置いた領域を返す
    /// - 変える: env, self.kernel32
    /// - 失敗: 変えうる env, self.kernel32 — 領域を確定した後で書けずに止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, &mut Env, crate::pe::Tls, (Word, Va)) -> Result<Result<(Va, u32), Resource>, End>)]
    pub(super) fn thread_tls(&mut self, env: &mut Env<'_>, dir: crate::pe::Tls, (word, pointer): (Word, Va)) -> Result<Result<(Va, u32), Resource>, End> {
        let template = usize::try_from(dir.end.wrapping_sub(dir.start)).map_err(|_| state("TLS の内容の長さ"))?;
        let mut data = vec![0u8; template];
        abi::read_into(self.core.process, env, Va::new(dir.start), &mut data).or_fault()?.map_err(|_| state("TLS の初めの内容を読めない"))?;
        let content = u32::try_from(template).ok().and_then(|len| len.checked_add(dir.zero_fill)).ok_or(state("TLS の内容の長さ"))?;
        let table_at = align_up(content, word.len()).ok_or(state("TLS の内容の長さ"))?;
        let Some(len) = table_at.checked_add(word.len()).and_then(PageLen::granules) else { return Ok(Err(Resource::BackingBytes)) };
        let block = match self.allocate(env, len, super::kernel32::vm::Origin::ThreadTls)? {
            Ok(block) => block,
            Err(resource) => return Ok(Err(resource)),
        };
        let table = block.wrapping_add(table_at);
        // 確保したばかりの領域は 0 なので、埋め草も、広い語の上の半分も書かない。
        abi::write_bytes(self.core.process, env, block, &data)
            .and_then(|()| abi::write_u32(self.core.process, env, table, block.get()))
            .and_then(|()| abi::write_u32(self.core.process, env, pointer, table.get()))
            .or_fault()?
            .map_err(|_| state("TLS の領域へ書けない"))?;
        Ok(Ok((block, len.get())))
    }

    /// TLS の関数の表 (実行ファイルの今の中身、0 の前まで)。
    ///
    /// # 契約
    /// - 拒む: 表を読めない、または 0 で終わらずに上限を超えれば `End`
    /// - 後: TLS の関数の表の、0 の前までの関数
    /// - 変える: env
    /// - 失敗: 変えうる env — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&Self, &mut Env, crate::pe::Tls) -> Result<Vec<u32>, End>)]
    pub(super) fn tls_callbacks(&self, env: &mut Env<'_>, dir: crate::pe::Tls) -> Result<Vec<u32>, End> {
        let mut found = Vec::new();
        if dir.callbacks == 0 {
            return Ok(found);
        }
        for index in 0..MAX_TLS_CALLBACKS {
            let at = Va::new(dir.callbacks).wrapping_add(index.wrapping_mul(4));
            let callback = abi::read_value::<u32>(self.core.process, env, at).or_fault()?.map_err(|_| state("TLS の関数の表を読めない"))?;
            if callback == 0 {
                return Ok(found);
            }
            found.push(callback);
        }
        Err(End::Unsupported(Unsupported::TlsCallbacks))
    }

    /// 知らせる関数 ([`Windows::notices`]) の `next` 番目を `reason` で呼ぶ。呼び終えたら `after`。
    ///
    /// # 契約
    /// - 拒む: 知らせる関数を読めない、知らせの理由と知らせた後が合わない、またはプロセスかスレッドを終えられなければ `End`
    /// - 後: `next` 番目の知らせる関数があれば `reason` で呼ぶ答え。無ければ、始めるときは 0 を返し、終えるときはプロセスかスレッドを `code` で終える
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — 終える途中で止まる
    ///
    /// 篩型で絞らない: 語はどの値でも (ゲストとの間で移すだけ)
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, TlsReason, u32, After) -> Result<Reply, End>)]
    pub(crate) fn notify(&mut self, env: &mut Env<'_>, thread: ThreadId, reason: TlsReason, next: u32, after: After) -> Result<Reply, End> {
        let notices = self.notices(env, reason)?;
        // msacm32 はゲストの DLL より先に初期化しているので、ゲストの DLL の後、実行ファイルの TLS の関数の前に片付ける。
        let upcoming = usize::try_from(next).ok().and_then(|at| notices.get(at));
        if let (TlsReason::ProcessDetach, After::Exit(code)) = (reason, after)
            && self.msacm32.keeps_drivers()
            && upcoming.is_none_or(|(_, base, _)| *base == self.core.image_base)
        {
            let at = super::api::At { thread, eip: 0 };
            return super::msacm32::own::leave(&mut super::ctx::Ctx::new(self, env, at), next, code);
        }
        if let Some(&(target, base, reserved)) = usize::try_from(next).ok().and_then(|at| notices.get(at)) {
            let args = vec![Arg::Value(base), Arg::Value(reason.value()), Arg::Value(reserved)];
            return Ok(Reply::Call(Callback { target, args, then: Then::Notify { reason, next: next.wrapping_add(1), after } }));
        }
        match (after, reason) {
            (After::Start, TlsReason::ProcessAttach | TlsReason::ThreadAttach) => {
                self.loader_leave(env, thread)?;
                Ok(Reply::Return(0))
            }
            (After::Exit(code), TlsReason::ProcessDetach) => {
                env.kernel.exit_process(self.core.process, ExitCode::new(u64::from(code)))?;
                Ok(Reply::Ended)
            }
            (After::Exit(code), TlsReason::ThreadDetach) => {
                self.loader_leave(env, thread)?;
                env.kernel.terminate_thread(thread, ExitCode::new(u64::from(code)))?;
                Ok(Reply::Ended)
            }
            (After::Start, TlsReason::ProcessDetach | TlsReason::ThreadDetach) | (After::Exit(_), TlsReason::ProcessAttach | TlsReason::ThreadAttach) => {
                Err(state("知らせの理由と、知らせた後が合わない"))
            }
        }
    }

    /// 知らせた関数 (`next` 番目の一つ前) が `result` を返した。プロセスの初めに DLL の初期化の関数が
    /// FALSE を返したら止め、そうでなければ次を知らせる。
    ///
    /// # 契約
    /// - 拒む: プロセスの初めに DLL の初期化の関数が FALSE を返した、または次を知らせられなければ `End`
    /// - 後: 次の知らせる関数を呼ぶか、知らせ終えた後の処理をする
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — 終える途中で止まる
    ///
    /// 篩型で絞らない: 語はどの値でも (ゲストとの間で移すだけ)
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, TlsReason, u32, After, u32) -> Result<Reply, End>)]
    pub(crate) fn notified(&mut self, env: &mut Env<'_>, thread: ThreadId, reason: TlsReason, next: u32, after: After, result: u32) -> Result<Reply, End> {
        if reason == TlsReason::ProcessAttach && result == 0 {
            let notices = self.notices(env, reason)?;
            let called = next.checked_sub(1).and_then(|at| usize::try_from(at).ok()).and_then(|at| notices.get(at));
            if let Some(name) = called.and_then(|&(target, _, _)| self.notice_module(target)) {
                return Err(End::Unsupported(Unsupported::DllInit(name.to_owned())));
            }
        }
        self.notify(env, thread, reason, next, after)
    }

    /// スレッドを `code` で終える。プロセスの最後のスレッドなら [`Windows::exit_process`]。FLS の後始末の関数を番号の順に呼び
    /// (ローダの錠を待たない、guest/loaderlock.golden の held.fls_cleaned)、錠に入ってから、知らせる関数があれば DLL_THREAD_DETACH で
    /// 呼んで終わる (Windows 実機の順、guest/flsexit.golden)。
    ///
    /// # 契約
    /// - 前: `thread` は動いているスレッド @caller
    /// - 拒む: 知らせる関数の表を読めないか、カーネルがスレッドを終えられなければ失敗
    /// - 後: 他にスレッドが無ければプロセスを `code` で終える @test(sake::guests entryret::the_default_host_matches_windows)。あればスレッドの FLS の欄とエラーの情報を外す。後始末 (FLS の次に情報の Release) があれば最初を呼ぶ `Reply::Call`。無ければ [`Windows::end_cleaned`] @test(sake::guests loaderlock::the_default_host_matches_windows) @test(sake::guests flsexit::the_default_host_matches_windows) @test(sake::guests threadexit::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — FLS の欄を外した後で止まる
    ///
    /// 篩型で絞らない: 語はどの値でも (ゲストとの間で移すだけ)
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, u32) -> Result<Reply, End>)]
    pub(crate) fn end_thread(&mut self, env: &mut Env<'_>, thread: ThreadId, code: u32) -> Result<Reply, End> {
        if self.core.threads.len() <= 1 {
            return self.exit_process(env, thread, code);
        }
        let mut pending = self.kernel32.fls.thread_ends(thread);
        pending.extend(self.held_error_info(env, thread)?);
        if let Some(reply) = super::kernel32::fls::cleanups(pending, FlsDone::End(Ending::Thread(code))) {
            return Ok(reply);
        }
        self.end_cleaned(env, thread, code)
    }

    /// 終わるスレッド `thread` が持つエラーの情報 (oleaut32 の SetErrorInfo) の Release。COM を初期化していないスレッドの情報は、Release せずに
    /// 忘れる (guest/errgive.golden)。
    ///
    /// # 契約
    /// - 拒む: 情報の関数の表を読めなければ `End`
    /// - 後: 情報の覚えは無い。Release する情報があれば、その関数と情報 @test(sake::guests errgive::the_default_host_matches_windows) @test(sake::guests errorder::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — 情報の覚えを消した後で止まる
    ///
    /// 篩型で絞らない: 整数を受け取らず、返す番地はどの値でも
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId) -> Result<Option<FlsCleanup>, End>)]
    fn held_error_info(&mut self, env: &mut Env<'_>, thread: ThreadId) -> Result<Option<FlsCleanup>, End> {
        let Some(object) = self.oleaut32.errors.thread_ends(thread) else { return Ok(None) };
        if !self.ole32.co_init.initialized(thread) {
            return Ok(None);
        }
        let function = super::oleaut32::errinfo::releaser(self.core.process, env, object)?;
        Ok(Some(FlsCleanup { function, value: object }))
    }

    /// FLS の後始末を終えたスレッドを `code` で終える: ローダの錠に入ってから [`Windows::detach`]。
    ///
    /// # 契約
    /// - 前: `thread` は動いているスレッド @caller
    /// - 拒む: 錠に入れないか、知らせる関数の表を読めないか、カーネルがスレッドを終えられなければ失敗
    /// - 後: 他のスレッドが錠を持っていれば、空くまで待ってからここをやり直す答え。無ければ [`Windows::detach`] の答え @test(sake::guests loaderlock::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — 錠に入った後で止まる
    ///
    /// 篩型で絞らない: 語はどの値でも (ゲストとの間で移すだけ)
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, u32) -> Result<Reply, End>)]
    pub(crate) fn end_cleaned(&mut self, env: &mut Env<'_>, thread: ThreadId, code: u32) -> Result<Reply, End> {
        if let Some(reply) = self.loader_enter(env, thread, LoaderResume::EndThread(code))? {
            return Ok(reply);
        }
        self.detach(env, thread, Ending::Thread(code))
    }

    /// ExitProcess: Windows と同じく、他のスレッドを終わらせてから、呼んだスレッドの FLS の後始末の関数を番号の順に
    /// 呼び、DLL の初期化の関数と TLS の関数を DLL_PROCESS_DETACH で呼び、`code` で終わる (guest/flsexit.golden)。
    ///
    /// # 契約
    /// - 拒む: 知らせる関数を読めない、またはスレッドかプロセスを終えられなければ `End`
    /// - 後: 後始末も知らせる関数も無ければ `code` で終える。あれば他のスレッドを終わらせてから、後始末を呼び始めるか [`Windows::detach`]
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — 他のスレッドを終わらせた後で止まる
    /// - 順序: 他のスレッドを終わらせ、FLS の後始末を呼び、知らせる
    ///
    /// 篩型で絞らない: 語はどの値でも (ゲストとの間で移すだけ)
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, u32) -> Result<Reply, End>)]
    pub(crate) fn exit_process(&mut self, env: &mut Env<'_>, thread: ThreadId, code: u32) -> Result<Reply, End> {
        if let Some(reply) = self.loader_enter(env, thread, LoaderResume::Entry)? {
            return Ok(reply);
        }
        let pending = self.kernel32.fls.thread_ends(thread);
        if pending.is_empty() && self.ends_quietly(env, TlsReason::ProcessDetach)? {
            env.kernel.exit_process(self.core.process, ExitCode::new(u64::from(code)))?;
            return Ok(Reply::Ended);
        }
        let others: Vec<ThreadId> = self.core.threads.keys().copied().filter(|other| *other != thread).collect();
        for other in others {
            env.kernel.terminate_thread(other, ExitCode::new(u64::from(code)))?;
        }
        match super::kernel32::fls::cleanups(pending, FlsDone::End(Ending::Process(code))) {
            Some(reply) => Ok(reply),
            None => self.detach(env, thread, Ending::Process(code)),
        }
    }

    /// `reason` で終わるときに、呼ぶゲストの関数が無いか。
    ///
    /// # 契約
    /// - 拒む: 知らせる関数を読めなければ `End`
    /// - 後: 知らせる関数 ([`Windows::notices`]) も、プロセスの終わりに msacm32 が片付ける駆動部も無ければ真 @test(sake::guests acmuser::the_default_host_matches_windows)
    /// - 変える: env
    /// - 失敗: 変えうる env — 読むために借りる。ゲストの状態は変えない
    fn ends_quietly(&self, env: &mut Env<'_>, reason: TlsReason) -> Result<bool, End> {
        let kept = reason == TlsReason::ProcessDetach && self.msacm32.keeps_drivers();
        Ok(!kept && self.notices(env, reason)?.is_empty())
    }

    /// FLS の後始末の後: 知らせる関数があれば DLL_THREAD_DETACH (スレッド) か DLL_PROCESS_DETACH (プロセス) で
    /// 呼んでから終了コードで終える。
    ///
    /// # 契約
    /// - 前: `thread` は動いていて、ローダの錠を持つスレッド @caller
    /// - 拒む: 知らせる関数の表を読めないか、錠を持っていないか、カーネルがスレッドかプロセスを終えられなければ失敗
    /// - 後: 知らせる関数が無ければスレッドかプロセスは終わり `Reply::Ended`。あれば最初の関数を呼ぶ `Reply::Call` (呼び終えたら終わる) @test(sake::guests tls::the_default_host_matches_windows) @test(sake::guests threadexit::the_default_host_matches_windows) @test(sake::guests flsexit::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — 知らせる関数の表を読んだ後で、終えられずに止まる
    pub(crate) fn detach(&mut self, env: &mut Env<'_>, thread: ThreadId, ending: Ending) -> Result<Reply, End> {
        let (reason, code) = match ending {
            Ending::Thread(code) => (TlsReason::ThreadDetach, code),
            Ending::Process(code) => (TlsReason::ProcessDetach, code),
        };
        if self.ends_quietly(env, reason)? {
            self.loader_leave(env, thread)?;
            match ending {
                Ending::Thread(_) => env.kernel.terminate_thread(thread, ExitCode::new(u64::from(code)))?,
                Ending::Process(_) => env.kernel.exit_process(self.core.process, ExitCode::new(u64::from(code)))?,
            }
            return Ok(Reply::Ended);
        }
        self.notify(env, thread, reason, 0, After::Exit(code))
    }

    /// スレッドの最後のエラーコードを書く。
    ///
    /// # 契約
    /// - 拒む: スレッドの状態が無い、またはスレッド環境へ書けなければ `End`
    /// - 後: スレッドの最後のエラーコードを `error` にする
    /// - 変える: env
    /// - 失敗: 変えうる env — 書く途中で止まる
    pub(super) fn set_last_error(&self, env: &mut Env<'_>, thread: ThreadId, error: WinError) -> Result<(), End> {
        self.keep_guest_error(env, thread, error.number())
    }

    /// スレッドの最後のエラーコードの欄へ、ゲストの渡した番号 `number` をそのまま書く (ws2_32 の WSASetLastError)。
    ///
    /// # 契約
    /// - 拒む: スレッドの状態が無い、またはスレッド環境へ書けなければ `End`
    /// - 後: スレッドの最後のエラーコードは `number` @test(sake::guests netaddr::the_default_host_matches_windows)
    /// - 変える: env
    /// - 失敗: 変えうる env — 書く途中で止まる
    ///
    /// 篩型で絞らない: 番号はどの値でも (ゲストの値を写すだけ)
    #[flux_rs::spec(fn(&Self, &mut Env, ThreadId, u32) -> Result<(), End>)]
    pub(super) fn keep_guest_error(&self, env: &mut Env<'_>, thread: ThreadId, number: u32) -> Result<(), End> {
        let teb = self.core.threads.get(&thread).ok_or(state("スレッドの状態が無い"))?.teb;
        abi::write_u32(self.core.process, env, last_error_at(teb), number).or_fault()?
            .map_err(|_| state("スレッド環境へ書けない"))
    }

    /// スレッドの最後のエラーコードを読む。
    ///
    /// # 契約
    /// - 拒む: スレッドの状態が無い、またはスレッド環境を読めなければ `End`
    /// - 後: スレッドの最後のエラーコード
    /// - 変える: env
    /// - 失敗: 変えうる env — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
    ///
    /// 篩型で絞らない: 整数を受け取らず、返す語はどの値でも (欄を返すだけ)
    #[flux_rs::spec(fn(&Self, &mut Env, ThreadId) -> Result<u32, End>)]
    pub(super) fn last_error(&self, env: &mut Env<'_>, thread: ThreadId) -> Result<u32, End> {
        let teb = self.core.threads.get(&thread).ok_or(state("スレッドの状態が無い"))?.teb;
        abi::read_value::<u32>(self.core.process, env, last_error_at(teb)).or_fault()?
            .map_err(|_| state("スレッド環境を読めない"))
    }

    /// 失敗として `value` を返す。最後のエラーコードを `error` にする。
    ///
    /// # 契約
    /// - 拒む: 最後のエラーを書けなければ `End`
    /// - 後: 最後のエラーコードを `error` にして `value` を返す答え
    /// - 変える: env
    /// - 失敗: 変えうる env — 書く途中で止まる
    ///
    /// 篩型で絞らない: 語はどの値でも (ゲストとの間で移すだけ)
    #[flux_rs::spec(fn(&Self, &mut Env, ThreadId, WinError, u32) -> Result<Reply, End>)]
    pub(super) fn fail(&self, env: &mut Env<'_>, thread: ThreadId, error: WinError, value: u32) -> Result<Reply, End> {
        self.set_last_error(env, thread, error)?;
        Ok(Reply::Return(value))
    }
}

/// スレッド環境 `teb` の、最後のエラーコードの欄の番地。
///
/// # 契約
/// - 後: 0x34 から 4 バイトの欄の先頭で、sake の書く他の欄と重ならない @kani(teb_last_error_field)
///
/// 篩型で絞らない: 番地はどの値でも (足すだけ)
#[flux_rs::spec(fn(Va) -> Va)]
const fn last_error_at(teb: Va) -> Va {
    teb.wrapping_add(TEB_LAST_ERROR)
}

/// 試験のための、一つのプロセスの互いに違うスレッド。
#[cfg(test)]
pub(in crate::win) fn some_threads<const N: usize>() -> [ThreadId; N] {
    let mut kernel = kome::Kernel::new(crate::host::Runs::default().next(), kome::Limits::DEFAULT).unwrap().0;
    let process = kernel.create_process(kome::AddrWidth::Bits32, kome::PageSize::new(4096).unwrap()).unwrap().0;
    [(); N].map(|()| kernel.create_thread(process, kome::Start::Ready).unwrap().0)
}
