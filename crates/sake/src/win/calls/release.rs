//! 終わったプロセスの、ホストの物を手放す。

use super::*;

impl Windows {
    /// 消えたスレッドの記録の終了の資源 (`last`) を、プロセスが生きていれば手放す。
    ///
    /// # 契約
    /// - 前: `last` は [`records::Records`] が記録を消したときに返した資源 @caller
    /// - 拒む: 終了の資源を手放せなければ `End`
    /// - 後: `last` があってプロセスが生きていれば、それを手放す @test(sake::guests threadexit::the_default_host_matches_windows)
    pub(in crate::win) fn release_exit(&self, env: &mut Env<'_>, last: Option<ObjectId>) -> Result<(), End> {
        if let Some(exit) = last
            && env.kernel.process_phase(self.core.process) == Ok(ProcessPhase::Alive)
        {
            env.kernel.release_object(self.core.process, exit)?;
        }
        Ok(())
    }

    /// 全てのプロセスの、ホストの資源を返す ([`Windows::release_host`])。終わり方に依らず、実行を終えるときに必ず通る
    /// ([`crate::run`] の `stop`)。休んでいるプロセスは一度ずつ動いているものと入れ替えて返す。二度目は何もしない。
    ///
    /// # 契約
    /// - 後: どのプロセスの開いたファイルも全て閉じ、閉じていない音の流れと HTML の部品を閉じる知らせを出す。動いているプロセスは元のまま @test(a_step_limit_anywhere_returns_every_host_file) @test(sake::reclaim a_child_process_left_running_returns_its_files)
    pub(crate) fn release_hosts(&mut self, loans: &mut Loans<'_>, env: &mut Env<'_>) {
        self.release_host(loans, env);
        let mut resting = std::mem::take(&mut self.procs.parked);
        for parked in resting.values_mut() {
            self.exchange(parked);
            self.release_host(loans, env);
            self.exchange(parked);
        }
        self.procs.parked = resting;
    }

    /// 動いているプロセスのホストの資源を返す: 開いたファイルを全て閉じ、閉じていない音の流れと、開いたままの HTML の部品を閉じる。
    /// 二度目は何もしない。
    ///
    /// # 契約
    /// - 後: 動いているプロセスの開いたファイルを全て閉じ、閉じていない音の流れを閉じる知らせを出す。二度目は何もしない @test(a_step_limit_anywhere_returns_every_host_file)
    fn release_host(&mut self, loans: &mut Loans<'_>, env: &mut Env<'_>) {
        self.core.files.close_all(env.host);
        for release in self.core.leaves.hooks().filter_map(|hooks| hooks.release_host) {
            release(loans, self.core.process, env);
        }
    }

    /// プロセスが終了した。ハンドルを全て閉じる。
    ///
    /// # 契約
    /// - 拒む: スレッドが残っていれば `End` (他は全て片付けた後)
    /// - 後: 終了コードを覚え、ハンドル・ホストの資源・記録・領域・転送・クリティカルセクションを全て片付ける @test(sake::guests process::the_default_host_matches_windows)
    /// - 失敗: 変えうる env, self — 片付けた後でスレッドが残っていると分かる @test(cancelling_anywhere_returns_every_host_file)
    pub fn process_exited(&mut self, loans: &mut Loans<'_>, env: &mut Env<'_>, code: ExitCode) -> Result<(), End> {
        self.core.exit = Some(return_words_64(code.get()).0);
        self.close_shared_at_exit(env)?;
        self.deliver_packets(env)?;
        self.core.handles.clear();
        for path in self.core.files.exit(env.host) {
            kernel32::notify::removed(&mut self.core, env, &path, kernel32::look::Kind::File)?;
        }
        self.release_host(loans, env);
        self.core.records.clear();
        self.own.kernel32.space.allocations.clear();
        // 読み込みの途中の写像の表はシステム全体なので、このプロセスの要求の分だけを外す。
        for io in self.core.transfers.keys() {
            self.own.kernel32.section_reads.remove(io);
        }
        self.core.transfers.clear();
        let bells = loans.forget(self.core.process);
        ring(env, &bells)?;
        self.own.kernel32.profile_reads.clear();
        self.own.kernel32.profile_writes.clear();
        self.own.kernel32.launches.clear();
        self.own.kernel32.critical.sections.clear();
        if self.core.threads.is_empty() { Ok(()) } else { Err(state("スレッドを残してプロセスが終了した")) }
    }
}

/// 鈴 `bells` を鳴らす。
pub(super) fn ring(env: &mut Env<'_>, bells: &[crate::win::leaf::Bell]) -> Result<(), End> {
    for bell in bells {
        env.kernel.signal(bell.process, bell.object, kome::SignalOp::Set(1))?;
    }
    Ok(())
}
