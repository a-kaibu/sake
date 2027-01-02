//! 同じ木と開いたものを分け合う、幾つかのプロセス。
//!
//! 他のモジュールの操作は、いつも今のプロセスとして働く。どのプロセスとして働くかは [`Files::switch`] で替える。

use crate::store::Store;
use crate::{Answer, Failure, Files, Identity, Refusal};

/// プロセスの番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Process(pub u32);

impl Process {
    /// `/proc` の中の名前。
    pub(crate) fn name(self) -> Vec<u8> {
        self.0.to_string().into_bytes()
    }
}

/// プロセスごとに持ち、分け合わないもの (記述子は [`crate::table`] が持つ)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Own {
    /// 利用者とグループ。
    pub(crate) identity: Identity,
    /// 作るものから外す権限 (umask)。
    pub(crate) mask: u16,
    /// 持っている制御端末の番号と、持ったときのセッション。
    pub(crate) terminal: Option<(u32, u32)>,
    /// 利用者の名前空間の権限で、許しを越えられる持ち主 (Linux の `capable_wrt_inode_uidgid`)。
    pub(crate) overridden: Option<Identity>,
    /// 普通のファイルを伸ばせる大きさの上限 (Linux の `RLIMIT_FSIZE`)。`u64::MAX` は上限なし。
    pub(crate) size_limit: u64,
}

/// 居ないプロセスを指している。
const ABSENT: Failure = Failure::Broken("居ないプロセス");

impl<S: Store> Files<S> {
    /// 今のプロセスを写した、新しいプロセス `child` を作る (fork)。今のプロセスは替えない。
    ///
    /// # 契約
    /// - 拒む: もう居る番号なら内部の食い違い @test(processes_share_what_was_open)
    /// - 後: 子は同じ番号の記述子で同じ開いたものを分け合い、同じ所に居て、同じプログラムを動かす @test(processes_share_what_was_open)
    pub fn fork(&mut self, child: Process) -> Answer<()> {
        if self.lives(child) {
            return Err(Failure::Broken("もう居るプロセス"));
        }
        let place = self.tree.current()?;
        let freed = self.tree.stand(child, Some(place))?;
        self.discard(freed)?;
        let freed = self.tree.root_at(child, Some(self.tree.root()))?;
        self.discard(freed)?;
        let descriptors = self.table.duplicate()?;
        self.others.insert(child, (self.own, descriptors));
        let program = self.program();
        let space = self.tree.mounts.space_of(self.tree.process());
        self.tree.mounts.enter(child, space);
        self.tree.run(child, program).map(|_| ())
    }

    /// 今のプロセスの記述子の表の大きさ (Linux の `max_fds`)。`select` は、これより上の番号を見ない。
    ///
    /// # 契約
    /// - 後: 64 から始まり、開いた番号に合わせて広がった大きさ @test(select_waits_like_linux)
    pub const fn table_size(&self) -> u32 {
        self.table.held_size()
    }

    /// プロセス `process` の、作るものから外す権限と、記述子の表の大きさ。居ないか終わっていれば `None`。
    ///
    /// # 契約
    /// - 後: 今のプロセスか、生きている他のプロセスのもの @test(processes_behave_like_linux)
    pub fn holdings(&self, process: Process) -> Option<(u16, u32)> {
        if process == self.tree.process() {
            return Some((self.own.mask, self.table.held_size()));
        }
        self.others.get(&process).map(|(own, descriptors)| (own.mask, descriptors.size()))
    }

    /// この後の操作を、プロセス `process` のものにする。
    ///
    /// # 契約
    /// - 拒む: 居ないか終わったプロセスなら内部の食い違いで、何も変えない @test(processes_share_what_was_open)
    /// - 後: 今のプロセスは `process` @test(processes_share_what_was_open)
    pub fn switch(&mut self, process: Process) -> Answer<()> {
        let before = self.tree.process();
        if process == before {
            return Ok(());
        }
        let (own, descriptors) = self.others.remove(&process).ok_or(ABSENT)?;
        let parked = (std::mem::replace(&mut self.own, own), self.table.replace(descriptors));
        self.others.insert(before, parked);
        self.tree.enter(process);
        Ok(())
    }

    /// 今のプロセス。
    #[must_use]
    pub const fn current_process(&self) -> Process {
        self.tree.process()
    }

    /// 今のプロセスを終え、使っていたものを全て放し、`next` を今のプロセスにする。`/proc` には、[`Files::forget`] まで残る。
    ///
    /// # 契約
    /// - 拒む: `next` が今のプロセスか、居なければ内部の食い違い、閉じたファイルの内容を捨てられなければ `Refusal::Io`
    /// - 後: 終わったプロセスの記述子は全て閉じていて、今のプロセスは `next` @test(processes_share_what_was_open)
    pub fn exit(&mut self, next: Process) -> Answer<()> {
        let ending = self.process().0;
        self.table.noted.unblock_process(ending);
        if !self.others.contains_key(&next) {
            return Err(ABSENT);
        }
        self.close_all()?;
        let ended = self.tree.process();
        // (受け取られるまで、`/proc` は制御端末を見せる)
        if let Some(terminal) = self.own.terminal {
            self.departed.insert(ended, terminal);
        }
        self.table.touch();
        self.switch(next)?;
        self.others.remove(&ended).ok_or(ABSENT)?;
        let freed = self.tree.root_at(ended, None)?;
        self.discard(freed)?;
        let freed = self.tree.stand(ended, None)?;
        self.discard(freed)?;
        let freed = self.tree.run(ended, None)?;
        self.discard(freed)?;
        self.tree.mounts.enter(ended, crate::tree::mounts::first());
        self.settle_mounts()
    }

    /// 終わったプロセス `process` を `/proc` から除く。
    ///
    /// # 契約
    /// - 拒む: 居るプロセスか、`/proc` に見せていなければ内部の食い違い @test(processes_share_what_was_open)
    /// - 後: `/proc/<番号>` は無い @test(processes_share_what_was_open)
    pub fn forget(&mut self, process: Process) -> Answer<()> {
        if self.lives(process) {
            return Err(Failure::Broken("終わっていないプロセス"));
        }
        self.departed.remove(&process);
        self.tree.hide(&self.rules, process)
    }

    /// プロセス `process` の持つ端末の番号と、持ったときのセッション。
    pub(crate) fn terminal_held_by(&self, process: Process) -> Option<(u32, u32)> {
        if process == self.tree.process() {
            return self.own.terminal;
        }
        match self.others.get(&process) {
            Some((own, _)) => own.terminal,
            None => self.departed.get(&process).copied(),
        }
    }

    /// 居て、終わっていないプロセスか。
    fn lives(&self, process: Process) -> bool {
        process == self.tree.process() || self.others.contains_key(&process)
    }
}

impl<S: Store> Files<S> {
    /// 今のプロセスの記述子の番号の上限 (この番号は使えない)。
    #[must_use]
    pub fn descriptor_limit(&self) -> u32 {
        self.table.descriptor_limit()
    }

    /// 今のプロセスの記述子の番号の上限を `limit` にする。開いている記述子は、上限より上でも使える。
    ///
    /// # 契約
    /// - 後: この後に開く記述子の番号は `limit` より小さい。写した子が継ぐ @test(sake-linux::native processes_behave_like_linux)
    pub fn set_descriptor_limit(&mut self, limit: u64) {
        self.table.set_descriptor_limit(limit);
    }

    /// 今のプロセスが普通のファイルを伸ばせる大きさの上限。`u64::MAX` は上限なし。
    #[must_use]
    pub const fn file_size_limit(&self) -> u64 {
        self.own.size_limit
    }

    /// 今のプロセスが普通のファイルを伸ばせる大きさの上限を `limit` にする。
    ///
    /// # 契約
    /// - 後: これより先へ書くか伸ばす操作は `Refusal::OverFileSizeLimit`。写した子が継ぐ @test(sake-linux::native processes_behave_like_linux)
    pub const fn set_file_size_limit(&mut self, limit: u64) {
        self.own.size_limit = limit;
    }

    /// 普通のファイルの終わりが `end` になることを、上限が許すか。
    pub(crate) fn within_size_limit(&self, end: u64) -> Answer<()> {
        if end > self.own.size_limit { Err(Refusal::OverFileSizeLimit.into()) } else { Ok(()) }
    }
}
