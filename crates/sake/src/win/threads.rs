//! スレッドの作成と、スレッド環境の最後のエラー。

use super::*;
use crate::win::callback::{Arg, Callback, Then};

/// スレッドの TLS を置いた結果。
struct Placed {
    /// TLS の内容と指し先の表を置いた領域 (先頭と長さ)。
    block: (Va, u32),
    /// 最初に実行するアドレス (最初の TLS の関数か開始関数)。
    eip: Va,
    /// 最初の ESP。
    esp: Va,
}

impl Windows {
    /// スレッドを作り、`start(parameter)` から実行できる状態にする。スレッド ID を返す。実行ファイルに
    /// TLS があれば、スレッドの TLS の内容を置き、`start` の前に TLS の関数を `reason` で呼ぶ。
    pub(super) fn spawn(&mut self, env: &mut Env<'_>, start: Va, parameter: u32, stack: u32, reason: TlsReason) -> Result<Result<u32, Resource>, End> {
        let Some(stack_len) = align_up(stack.max(PAGE), GRANULE) else { return Ok(Err(Resource::BackingBytes)) };
        let Some(stack_base) = self.find_user(env, stack_len)? else { return Ok(Err(Resource::Mappings)) };
        if let Err(resource) = env.commit(self.process, stack_base, stack_len, Prot::READ_WRITE)? {
            return Ok(Err(resource));
        }
        let teb = match self.system_page(env)? {
            Ok(teb) => teb,
            Err(resource) => {
                self.unmap(env, stack_base, stack_len)?;
                return Ok(Err(resource));
            }
        };
        let undo = |win: &Windows, env: &mut Env<'_>| -> Result<(), End> {
            win.unmap(env, stack_base, stack_len)?;
            win.unmap(env, teb, PAGE)
        };
        let spec = SignalSpec::new(SignalMode::Consume, 0, 1);
        let io_done = match or_limit(env.kernel.create_object(self.process, spec))? {
            Ok(object) => object,
            Err(resource) => {
                undo(self, env)?;
                return Ok(Err(resource));
            }
        };
        let (thread, exit) = match or_limit(env.kernel.create_thread(self.process, Start::Ready))? {
            Ok(created) => created,
            Err(resource) => {
                env.kernel.release_object(self.process, io_done)?;
                undo(self, env)?;
                return Ok(Err(resource));
            }
        };
        // 終了通知の資源は、スレッドのハンドルが残る間も答えられるように保持する。
        // まだ一命令も実行していないスレッドを終わらせる。終了の知らせは捨てる。
        let abandon = |win: &mut Windows, env: &mut Env<'_>| -> Result<(), End> {
            env.kernel.terminate_thread(thread, ExitCode::new(0))?;
            win.discarded.insert(thread);
            env.kernel.release_object(win.process, io_done)?;
            undo(win, env)
        };
        if let Err(resource) = or_limit(env.kernel.retain_object(self.process, exit))? {
            abandon(self, env)?;
            return Ok(Err(resource));
        }

        let id = self.next_thread_id;
        self.next_thread_id = id.wrapping_add(4);
        let top = stack_base.wrapping_add(stack_len);
        // 開始関数から見て、復帰先 (境界の入口 0) と引数が積んである。
        let esp = top.wrapping_add(16u32.wrapping_neg());
        let fields = [
            (TEB_EXCEPTION_LIST, NO_HANDLER),
            (TEB_STACK_BASE, top.get()),
            (TEB_STACK_LIMIT, stack_base.get()),
            (TEB_SELF, teb.get()),
            (TEB_PROCESS_ID, PROCESS_ID),
            (TEB_THREAD_ID, id),
            (TEB_PEB, self.peb.get()),
            (TEB_LAST_ERROR, 0),
        ];
        env.mem(self.process, |mem| {
            for (offset, value) in fields {
                mem.write_u32(teb.wrapping_add(offset), value)?;
            }
            mem.write_u32(esp, GATE_FIRST)?;
            mem.write_u32(esp.wrapping_add(4), parameter)
        })?
        .map_err(|_| state("新しいスレッドの領域へ書けない"))?;

        let (tls, eip, esp) = match self.tls {
            None => (None, start, esp),
            Some(dir) => match self.thread_tls(env, dir, teb, start, esp, reason)? {
                Ok(placed) => (Some(placed.block), placed.eip, placed.esp),
                Err(resource) => {
                    env.kernel.release_object(self.process, exit)?;
                    abandon(self, env)?;
                    return Ok(Err(resource));
                }
            },
        };
        let mut cpu = Cpu::new(eip.get());
        cpu.set_reg(Reg::Esp, esp.get());
        cpu.fs_base = teb.get();
        self.threads.insert(thread, ThreadState { cpu, id, teb, stack: stack_base, stack_len, tls, io_done, pending: None, callbacks: Vec::new() });
        self.records.insert(id, ThreadRecord { thread: Some(thread), exit, code: None, handles: 0 });
        Ok(Ok(id))
    }

    /// スレッドの TLS: 初めの内容 (実行ファイルの今の中身) と 0 の埋め草をページの境から置き、その後に
    /// 指し先の表 (番号 0 が実行ファイル) を置いて、スレッド環境から指す。TLS の関数の表を読み、
    /// スタックの `esp` (`start` の戻り先と引数がある) の下へ、関数を順に呼んでから `start` へ移る
    /// 枠を積む: 各関数 (stdcall、引数はイメージの基底・`reason`・0) の戻り先が次の関数で、最後の戻り先が
    /// `start`。置いた領域と、最初に実行するアドレスと ESP を返す。
    fn thread_tls(&mut self, env: &mut Env<'_>, dir: crate::pe::Tls, teb: Va, start: Va, esp: Va, reason: TlsReason) -> Result<Result<Placed, Resource>, End> {
        let template = usize::try_from(dir.end.wrapping_sub(dir.start)).map_err(|_| state("TLS の内容の長さ"))?;
        let mut data = vec![0u8; template];
        env.mem(self.process, |mem| mem.read(Va::new(dir.start), &mut data))?.map_err(|_| state("TLS の初めの内容を読めない"))?;
        let callbacks = self.tls_callbacks(env, dir)?;
        let content = u32::try_from(template).ok().and_then(|len| len.checked_add(dir.zero_fill)).ok_or(state("TLS の内容の長さ"))?;
        let table_at = align_up(content, 4).ok_or(state("TLS の内容の長さ"))?;
        let Some(len) = table_at.checked_add(4).and_then(|end| align_up(end, GRANULE)) else { return Ok(Err(Resource::BackingBytes)) };
        let Some(block) = self.find_user(env, len)? else { return Ok(Err(Resource::Mappings)) };
        if let Err(resource) = env.commit(self.process, block, len, Prot::READ_WRITE)? {
            return Ok(Err(resource));
        }
        let table = block.wrapping_add(table_at);
        let base = self.image_base;
        let frames = u32::try_from(callbacks.len()).map_err(|_| state("TLS の関数の数"))?;
        let first = esp.wrapping_add(frames.wrapping_mul(16).wrapping_neg());
        env.mem(self.process, |mem| {
            // 確保したばかりの領域は 0 なので、埋め草は書かない。
            mem.write(block, &data)?;
            mem.write_u32(table, block.get())?;
            mem.write_u32(teb.wrapping_add(TEB_TLS_POINTER), table.get())?;
            let mut at = first;
            for next in callbacks.iter().skip(1).copied().chain([start.get()]).take(callbacks.len()) {
                mem.write_u32(at, next)?;
                mem.write_u32(at.wrapping_add(4), base)?;
                mem.write_u32(at.wrapping_add(8), reason.value())?;
                mem.write_u32(at.wrapping_add(12), 0)?;
                at = at.wrapping_add(16);
            }
            Ok::<(), sake_cpu::exec::MemFault>(())
        })?
        .map_err(|_| state("TLS の領域へ書けない"))?;
        let eip = callbacks.first().map_or(start, |callback| Va::new(*callback));
        Ok(Ok(Placed { block: (block, len), eip, esp: first }))
    }

    /// TLS の関数の表 (実行ファイルの今の中身、0 の前まで)。
    pub(super) fn tls_callbacks(&self, env: &mut Env<'_>, dir: crate::pe::Tls) -> Result<Vec<u32>, End> {
        let mut found = Vec::new();
        if dir.callbacks == 0 {
            return Ok(found);
        }
        for index in 0..MAX_TLS_CALLBACKS {
            let at = Va::new(dir.callbacks).wrapping_add(index.wrapping_mul(4));
            let callback = env.mem(self.process, |mem| mem.read_u32(at))?.map_err(|_| state("TLS の関数の表を読めない"))?;
            if callback == 0 {
                return Ok(found);
            }
            found.push(callback);
        }
        Err(End::Unsupported(Unsupported::TlsCallbacks))
    }

    /// 終わるスレッド (`reason` が DLL_THREAD_DETACH) かプロセス (DLL_PROCESS_DETACH) の TLS の関数の
    /// `next` 番目を呼ぶ。呼び終えたら、スレッドかプロセスを `code` で終わらせる。
    pub(crate) fn tls_detach(&mut self, env: &mut Env<'_>, thread: ThreadId, reason: TlsReason, next: u32, code: u32) -> Result<Reply, End> {
        let callbacks = match self.tls {
            Some(dir) => self.tls_callbacks(env, dir)?,
            None => Vec::new(),
        };
        if let Some(target) = usize::try_from(next).ok().and_then(|at| callbacks.get(at)).copied() {
            let args = vec![Arg::Value(self.image_base), Arg::Value(reason.value()), Arg::Value(0)];
            return Ok(Reply::Call(Callback { target, args, then: Then::TlsDetach { reason, next: next.wrapping_add(1), code } }));
        }
        match reason {
            TlsReason::ProcessDetach => env.kernel.exit_process(self.process, ExitCode::new(u64::from(code)))?,
            TlsReason::ThreadDetach => env.kernel.terminate_thread(thread, ExitCode::new(u64::from(code)))?,
            TlsReason::ProcessAttach | TlsReason::ThreadAttach => return Err(state("終わるときの TLS の理由でない")),
        }
        Ok(Reply::Ended)
    }

    /// ExitProcess: Windows と同じく、他のスレッドを終わらせてから、TLS の関数を DLL_PROCESS_DETACH で
    /// 呼び、`code` で終わる。
    pub(crate) fn exit_process(&mut self, env: &mut Env<'_>, thread: ThreadId, code: u32) -> Result<Reply, End> {
        if self.tls.is_none() {
            env.kernel.exit_process(self.process, ExitCode::new(u64::from(code)))?;
            return Ok(Reply::Ended);
        }
        let others: Vec<ThreadId> = self.threads.keys().copied().filter(|other| *other != thread).collect();
        for other in others {
            env.kernel.terminate_thread(other, ExitCode::new(u64::from(code)))?;
        }
        self.tls_detach(env, thread, TlsReason::ProcessDetach, 0, code)
    }

    /// スレッドの最後のエラーコードを書く。
    pub(super) fn set_last_error(&self, env: &mut Env<'_>, thread: ThreadId, error: WinError) -> Result<(), End> {
        let teb = self.threads.get(&thread).ok_or(state("スレッドの状態が無い"))?.teb;
        env.mem(self.process, |mem| mem.write_u32(teb.wrapping_add(TEB_LAST_ERROR), error.0))?
            .map_err(|_| state("スレッド環境へ書けない"))
    }

    /// スレッドの最後のエラーコードを読む。
    pub(super) fn last_error(&self, env: &mut Env<'_>, thread: ThreadId) -> Result<u32, End> {
        let teb = self.threads.get(&thread).ok_or(state("スレッドの状態が無い"))?.teb;
        env.mem(self.process, |mem| mem.read_u32(teb.wrapping_add(TEB_LAST_ERROR)))?
            .map_err(|_| state("スレッド環境を読めない"))
    }

    /// 失敗として `value` を返す。最後のエラーコードを `error` にする。
    pub(super) fn fail(&self, env: &mut Env<'_>, thread: ThreadId, error: WinError, value: u32) -> Result<Reply, End> {
        self.set_last_error(env, thread, error)?;
        Ok(Reply::Return(value))
    }
}
