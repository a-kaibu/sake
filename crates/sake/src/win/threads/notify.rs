//! DLL の入口への、スレッドの始まりと終わりの知らせ。

use super::*;

impl Windows {
    /// スレッドの TLS: 初めの内容 (実行ファイルの今の中身) と 0 の埋め草をページの境から置き、その後に
    /// 指し先の表 (番号 0 が実行ファイル) を語の幅の境に置いて、スレッド環境の欄 `pointer` から指す。置いた領域を返す。
    #[flux_rs::spec(fn(&mut Self, &mut Env, crate::pe::Tls, (Word, Va)) -> Result<Result<(Va, u32), Resource>, End>)]
    pub(in crate::win) fn thread_tls(&mut self, env: &mut Env<'_>, dir: crate::pe::Tls, (word, pointer): (Word, Va)) -> Result<Result<(Va, u32), Resource>, End> {
        let plan = Template { start: dir.start, end: dir.end, zero_fill: dir.zero_fill }.plan(word.size()).ok_or(state("TLS の内容の長さ"))?;
        let template = usize::try_from(plan.data).map_err(|_| state("TLS の内容の長さ"))?;
        let data = abi::read_vec(self.core.process, env, Va::new(dir.start), template).or_fault()?.map_err(|_| state("TLS の初めの内容を読めない"))?;
        let Some(len) = PageLen::granules(plan.bytes) else { return Ok(Err(Resource::BackingBytes)) };
        let block = match self.allocate(env, len, super::super::kernel32::vm::Origin::ThreadTls)? {
            Ok(block) => block,
            Err(resource) => return Ok(Err(resource)),
        };
        let table = Va::new(plan.table(block.get()));
        // 確保したばかりの領域は 0 なので、埋め草も、広い語の上の半分も書かない。
        abi::write_bytes(self.core.process, env, block, &data)
            .and_then(|()| abi::write_u32(self.core.process, env, table, block.get()))
            .and_then(|()| abi::write_u32(self.core.process, env, pointer, table.get()))
            .or_fault()?
            .map_err(|_| state("TLS の領域へ書けない"))?;
        Ok(Ok((block, len.get())))
    }

    /// TLS の関数の表 (実行ファイルの今の中身、0 の前まで)。
    #[flux_rs::spec(fn(&Self, &mut Env, crate::pe::Tls) -> Result<Vec<u32>, End>)]
    pub(in crate::win) fn tls_callbacks(&self, env: &mut Env<'_>, dir: crate::pe::Tls) -> Result<Vec<u32>, End> {
        let mut found = Vec::new();
        if dir.callbacks == 0 {
            return Ok(found);
        }
        let word = self.word();
        for index in 0..MAX_TLS_CALLBACKS {
            let at = Va::new(Entry { index, width: word.size() }.address(dir.callbacks));
            // 表の欄は番地の幅の語。x64 のイメージも 4 GiB より下に置くので、番地は 32 ビットに収まる。
            let callback = match word {
                Word::Narrow => abi::read_value::<u32>(self.core.process, env, at).or_fault()?.map(u64::from),
                Word::Wide => abi::read_value::<u64>(self.core.process, env, at).or_fault()?,
            };
            let callback = u32::try_from(callback.map_err(|_| state("TLS の関数の表を読めない"))?).map_err(|_| state("4 GiB より上の TLS の関数"))?;
            if callback == 0 {
                return Ok(found);
            }
            found.push(callback);
        }
        Err(End::Unsupported(Unsupported::TlsCallbacks))
    }

    /// 知らせる関数 ([`Windows::notices`]) の `next` 番目を `reason` で呼ぶ。呼び終えたら `after`。
    #[flux_rs::spec(fn(&mut Self, &mut Loans, &mut Env, ThreadId, (TlsReason, u32, After)) -> Result<Reply, End>)]
    pub(crate) fn notify(&mut self, loans: &mut Loans<'_>, env: &mut Env<'_>, thread: ThreadId, (reason, next, after): (TlsReason, u32, After)) -> Result<Reply, End> {
        // 片付けのある葉の DLL はゲストの DLL より先に初期化しているので、ゲストの DLL の後、実行ファイルの TLS の関数の前に片付ける。
        if let (TlsReason::ProcessDetach, After::Exit(code)) = (reason, after)
            && let Some(departing) = self.departing(loans)?
        {
            let notices = self.notices(env, reason)?;
            let upcoming = usize::try_from(next).ok().and_then(|at| notices.get(at));
            if upcoming.is_none_or(|(_, base, _)| *base == self.core.image_base) {
                return (departing.leave)(loans, (self, env), super::super::api::At { thread, eip: 0 }, Departure::new(next, code));
            }
        }
        self.notify_on(env, thread, (reason, next, after))
    }

    /// プロセスの終わりに片付けるものを持つ葉の DLL の、片付けの関数。
    ///
    /// # 契約
    /// - 拒む: 組み立てる側が状態を持たない葉の DLL なら `End`
    /// - 後: [`super::leaf::Departing::keeps`] が真の葉の DLL の関数。無ければ `None` @test(sake::guests acmuser::the_default_host_matches_windows)
    /// - 失敗: 変えうる loans — 状態を借りるだけで、中身は変えない
    pub(super) fn departing(&self, loans: &mut Loans<'_>) -> Result<Option<&'static Departing>, End> {
        for departing in self.core.leaves.hooks().filter_map(|hooks| hooks.departing.as_ref()) {
            if (departing.keeps)(loans, self.core.process)? {
                return Ok(Some(departing));
            }
        }
        Ok(None)
    }

    /// [`Windows::notify`] の、葉の DLL の片付けの後。
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, (TlsReason, u32, After)) -> Result<Reply, End>)]
    pub(in crate::win) fn notify_on(&mut self, env: &mut Env<'_>, thread: ThreadId, (reason, next, after): (TlsReason, u32, After)) -> Result<Reply, End> {
        let notices = self.notices(env, reason)?;
        if let Some(&(target, base, reserved)) = usize::try_from(next).ok().and_then(|at| notices.get(at)) {
            let args = vec![Arg::Value(base), Arg::Value(reason.value()), Arg::Value(reserved)];
            return Ok(Reply::Call(Callback { target, args: args.into(), then: Then::Notify { reason, next: next.wrapping_add(1), after } }));
        }
        match (after, reason) {
            (After::Start, TlsReason::ProcessAttach | TlsReason::ThreadAttach) => {
                self.loader_leave(env, thread)?;
                Ok(super::super::kernel32::apc::started((&mut self.own.kernel32, &mut self.core, env), thread))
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
    #[flux_rs::spec(fn(&mut Self, &mut Loans, &mut Env, ThreadId, (TlsReason, u32, After), u32) -> Result<Reply, End>)]
    pub(crate) fn notified(&mut self, loans: &mut Loans<'_>, env: &mut Env<'_>, thread: ThreadId, (reason, next, after): (TlsReason, u32, After), result: u32) -> Result<Reply, End> {
        if reason == TlsReason::ProcessAttach && result == 0 {
            let notices = self.notices(env, reason)?;
            let called = next.checked_sub(1).and_then(|at| usize::try_from(at).ok()).and_then(|at| notices.get(at));
            if let Some(name) = called.and_then(|&(target, _, _)| self.notice_module(target)) {
                return Err(End::Unsupported(Unsupported::DllInit(name.to_owned())));
            }
        }
        self.notify(loans, env, thread, (reason, next, after))
    }
}
