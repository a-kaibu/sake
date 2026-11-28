//! スレッドの作成と、スレッド環境の最後のエラー。

use super::*;

impl Windows {
    /// スレッドを作り、`start(parameter)` から実行できる状態にする。スレッド ID を返す。
    pub(super) fn spawn(&mut self, env: &mut Env<'_>, start: Va, parameter: u32, stack: u32) -> Result<Result<u32, Resource>, End> {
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
        if let Err(resource) = or_limit(env.kernel.retain_object(self.process, exit))? {
            // まだ一命令も実行していないスレッドを終わらせる。終了の知らせは捨てる。
            env.kernel.terminate_thread(thread, ExitCode::new(0))?;
            self.discarded.insert(thread);
            env.kernel.release_object(self.process, io_done)?;
            undo(self, env)?;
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

        let mut cpu = Cpu::new(start.get());
        cpu.set_reg(Reg::Esp, esp.get());
        cpu.fs_base = teb.get();
        self.threads.insert(thread, ThreadState { cpu, id, teb, stack: stack_base, stack_len, io_done, pending: None, callbacks: Vec::new() });
        self.records.insert(id, ThreadRecord { thread: Some(thread), exit, code: None, handles: 0 });
        Ok(Ok(id))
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
