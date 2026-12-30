//! スレッドの作成と、スレッド環境の最後のエラー。

use crate::guest::PageLen;
use crate::win::abi::{self, Guest};
use super::*;
use sake_kernel32_core::thread::layout::{Entry, Stack, Template, at_first_frame};
use super::leaf::{Departing, Departure, Loans};
use crate::win::word::Word;
use crate::win::callback::{After, Arg, Callback, Ending, FlsCleanup, FlsDone, Then};
mod notify;
mod end;
mod state;

#[cfg(kani)]
mod proofs;

/// 32 ビットのスレッドを始めるときの x87 の制御語: 全ての例外を隠し、53 ビットの精度、最も近い値への丸め。
const THREAD_CONTROL: u16 = 0x027F;

/// 開始関数に着いたときの EFLAGS (割り込みの許し・ZF・PF)。
const START_FLAGS: u32 = 0x246;

impl Core {
    /// スレッド `thread` に SetThreadLocale で設定した地域。
    ///
    /// # 契約
    /// - 後: 設定していれば、その地域 @test(sake::guests thrlocale::the_default_host_matches_windows)
    #[must_use]
    pub fn thread_locale(&self, thread: ThreadId) -> Option<ThreadLocale> {
        self.threads.get(&thread).and_then(|state| state.locale)
    }

    /// スレッド `thread` の地域の欄 (無いスレッドは `None`)。
    ///
    /// # 契約
    /// - 後: そのスレッドだけの欄 @test(sake::guests thrlocale::the_default_host_matches_windows)
    pub fn thread_locale_mut(&mut self, thread: ThreadId) -> Option<&mut Option<ThreadLocale>> {
        self.threads.get_mut(&thread).map(|state| &mut state.locale)
    }

    /// 番号 `id` の生きているスレッド。
    ///
    /// # 契約
    /// - 後: 終わったスレッドは `None` @test(sake::guests imperson::the_default_host_matches_windows)
    #[must_use]
    pub fn thread_numbered(&self, id: u32) -> Option<ThreadId> {
        self.records.thread(id)
    }

    /// スレッド `thread` のなりすまし。
    ///
    /// # 契約
    /// - 後: 始めて戻していなければ、その水準。終わったスレッドは `None` @test(sake::guests imperson::the_default_host_matches_windows)
    #[must_use]
    pub fn impersonation(&self, thread: ThreadId) -> Option<sake_advapi32_core::token::Worn> {
        self.threads.get(&thread).and_then(|state| state.impersonation)
    }

    /// スレッド `thread` のなりすましを `worn` にする (`None` は戻す)。
    ///
    /// # 契約
    /// - 後: そのスレッドだけのなりすましが変わる。無いスレッドには何もしない @test(sake::guests imperson::the_default_host_matches_windows)
    pub fn set_impersonation(&mut self, thread: ThreadId, worn: Option<sake_advapi32_core::token::Worn>) {
        if let Some(state) = self.threads.get_mut(&thread) {
            state.impersonation = worn;
        }
    }

    /// スレッド `thread` が渡したコードページの番号 `code_page` の指す番号。CP_THREAD_ACP は、地域を設定していれば
    /// その地域の ANSI コードページになる (guest/thrlocale.golden)。
    ///
    /// # 契約
    /// - 拒む: Unicode だけの地域 (ANSI コードページの無い地域) を設定した CP_THREAD_ACP は `None` (変換の結果を追い切れていない)
    /// - 後: 他の番号と、地域を設定していないスレッドの CP_THREAD_ACP は、渡した番号 @test(sake::guests thrlocale::the_default_host_matches_windows)
    #[must_use]
    pub fn thread_page(&self, thread: ThreadId, code_page: u32) -> Option<u32> {
        const CP_THREAD_ACP: u32 = 3;
        match self.thread_locale(thread) {
            Some(locale) if code_page == CP_THREAD_ACP => (locale.ansi != 0).then_some(u32::from(locale.ansi)),
            Some(_) | None => Some(code_page),
        }
    }
}

impl Windows {
    /// 入口 `gate` から引数 `parameter` で始まる、DLL の通知や時計のスレッド (戻る所の無いスレッド) と、
    /// それを起こす消費する印を作る。winmm と dsound の `needs.rs` が使う。
    ///
    /// # 契約
    /// - 拒む: 資源かスレッドを作れなければ `Limit`。スレッドの記録が無ければ内部の不変条件の違反
    /// - 後: 作って走れるスレッドと、立っていない起こす印 @test(sake::guests mmtimer::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &mut Env, Va, u32) -> Result<(ThreadId, ObjectId), End>)]
    pub fn start_service(&mut self, env: &mut Env<'_>, gate: Va, parameter: u32) -> Result<(ThreadId, ObjectId), End> {
        /// 通知のスレッドのスタックの大きさ。
        const SERVICE_STACK: PageLen = PageLen::GRANULE;
        let wake = or_limit(env.kernel.create_object(self.core.process, SignalSpec::new(SignalMode::Consume, 1)))?.map_err(End::Limit)?;
        let id = self.spawn(env, gate, parameter, SERVICE_STACK, TlsReason::ThreadAttach, Start::Ready)?.map_err(End::Limit)?;
        let thread = self.core.records.thread(id).ok_or(state("通知のスレッドが無い"))?;
        self.furnish_service(env, (thread, id), SERVICE_STACK)?;
        Ok((thread, wake))
    }

    /// スレッドを作り、`start(parameter)` から実行できる状態にする。スレッド ID を返す。実行ファイルに
    /// TLS があれば、スレッドの TLS の内容を置く。知らせる関数 ([`Windows::notices`]) があれば、
    /// スレッドは知らせの入口から始まり、関数を `reason` で呼んでから `start` へ移る。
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
        let stack = Stack { base: stack_base.get(), len: stack_len.get() };
        let top = Va::new(stack.top());
        // 開始関数から見て、復帰先 (境界の入口 0) と引数が積んである。その上に例外ハンドラの連なりの
        // 底の登録 (次は連なりの終わり、ハンドラは底のハンドラ) を置く (guest/seh.golden の initial)。
        let esp = Va::new(stack.first_esp());
        let bottom = esp.wrapping_add(8);
        let words = [
            (teb.wrapping_add(TEB_EXCEPTION_LIST), bottom.get()),
            (teb.wrapping_add(TEB_STACK_BASE), top.get()),
            (teb.wrapping_add(TEB_STACK_LIMIT), stack_base.get()),
            (teb.wrapping_add(super::kernel32::fiber::TEB_FIBER), super::kernel32::fiber::NOT_A_FIBER),
            (teb.wrapping_add(TEB_SELF), teb.get()),
            (teb.wrapping_add(TEB_PROCESS_ID), self.core.pid),
            (teb.wrapping_add(TEB_THREAD_ID), id),
            (teb.wrapping_add(TEB_PEB), self.core.peb.get()),
            (teb.wrapping_add(TEB_LAST_ERROR), 0),
            (esp, GATE_FIRST),
            (esp.wrapping_add(4), parameter),
            (bottom, NO_HANDLER),
            (bottom.wrapping_add(4), Self::bottom_gate()),
        ];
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
        self.core.threads.insert(thread, ThreadState { cpu, id, start: start.get(), teb, stack: stack_base, tls, expansion: None, attach, io_done, pending: None, parked: None, callbacks: Vec::new(), locale: None, impersonation: None });
        self.core.records.open(id, thread, exit, self.own.kernel32.settings.habits(), env.host.wall().utc);
        Ok(Ok(id))
    }

    /// スレッドの最後のエラーコードを書く。
    pub(super) fn set_last_error(&self, env: &mut Env<'_>, thread: ThreadId, error: WinError) -> Result<(), End> {
        self.keep_guest_error(env, thread, error.number())
    }

    /// スレッドの最後のエラーコードの欄へ、ゲストの渡した番号 `number` をそのまま書く (ws2_32 の WSASetLastError)。
    ///
    /// # 契約
    /// - 拒む: スレッドの状態が無い、またはスレッド環境へ書けなければ `End`
    /// - 後: スレッドの最後のエラーコードは `number` @test(sake::guests netaddr::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, &mut Env, ThreadId, u32) -> Result<(), End>)]
    pub fn keep_guest_error(&self, env: &mut Env<'_>, thread: ThreadId, number: u32) -> Result<(), End> {
        let teb = self.core.threads.get(&thread).ok_or(state("スレッドの状態が無い"))?.teb;
        abi::write_u32(self.core.process, env, last_error_at(teb), number).or_fault()?
            .map_err(|_| state("スレッド環境へ書けない"))
    }

    /// スレッドの最後のエラーコードを読む。
    #[flux_rs::spec(fn(&Self, &mut Env, ThreadId) -> Result<u32, End>)]
    pub fn last_error(&self, env: &mut Env<'_>, thread: ThreadId) -> Result<u32, End> {
        let teb = self.core.threads.get(&thread).ok_or(state("スレッドの状態が無い"))?.teb;
        abi::read_value::<u32>(self.core.process, env, last_error_at(teb)).or_fault()?
            .map_err(|_| state("スレッド環境を読めない"))
    }

    /// 失敗として `value` を返す。最後のエラーコードを `error` にする。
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
const fn last_error_at(teb: Va) -> Va {
    teb.wrapping_add(TEB_LAST_ERROR)
}

impl Core {
    /// このプロセスの生きているスレッド `thread` の、ゲストに見せるスレッド ID。
    #[must_use]
    pub fn thread_id(&self, thread: ThreadId) -> Option<u32> {
        self.threads.get(&thread).map(|entry| entry.id)
    }

    /// このプロセスの、スレッド ID が `id` の生きているスレッド。
    ///
    /// # 契約
    /// - 拒む: 無ければ `None`
    /// - 後: [`Core::thread_id`] が `id` を答えるスレッド @test(sake::guests threadinfo::the_default_host_matches_windows)
    #[must_use]
    pub fn thread_with_id(&self, id: u32) -> Option<ThreadId> {
        self.threads.iter().find(|(_, entry)| entry.id == id).map(|(thread, _)| *thread)
    }

    /// このプロセスの生きているスレッド `thread` の、スレッドの環境の領域 (TEB) の番地。
    #[must_use]
    pub fn teb_of(&self, thread: ThreadId) -> Option<Va> {
        self.threads.get(&thread).map(|entry| entry.teb)
    }
}

impl sake_kernel32_core::handles::ThreadIds for Core {
    fn thread_with_id(&self, id: u32) -> Option<ThreadId> {
        Core::thread_with_id(self, id)
    }
}

impl sake_kernel32_core::handles::Session for Core {
    fn handles(&mut self) -> &mut sake_kernel32_core::handles::Handles {
        &mut self.handles
    }

    fn has_thread(&self, id: u32) -> bool {
        self.thread_with_id(id).is_some()
    }
}
