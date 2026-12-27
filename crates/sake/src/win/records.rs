//! スレッドの記録: スレッド ID から、動いている kome のスレッド・終了の資源・終了コード・ハンドルの数へ。
//!
//! スレッドの作成・終了・ハンドルの開け閉め・作りかけの取りやめで一緒に整合させる表 (記録、次に渡す
//! ID、取りやめたスレッド) は、この型の private な欄で、ここの操作だけが変える (レビュー c874c9f §3.3)。
//! 記録は、スレッドが終わっていてハンドルも無くなったときに一度だけ消え、そのとき終了の資源を返す
//! ([`Records::finish`] と [`Records::close`] のどちらが最後でも同じ)。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_ordered::{BTreeMap, BTreeSet};

use crate::win::kernel32::affinity::{Mask, Placement};
use sake_kernel32_core::thread::priority::Priority;
use crate::win::kernel32::settings::Habits;
use crate::win::{Core, state};
use crate::end::End;

/// スレッドかプロセスの、始まりと終わりの時刻と、使った CPU の時間。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Lifespan {
    /// 始まった時刻 (1601 年からの 100 ナノ秒)。
    #[save(1)]
    pub created: u64,
    /// 終わった時刻 (まだなら 0)。
    #[save(2)]
    pub exited: u64,
    /// 使った CPU の時間 (ナノ秒)。
    #[save(3)]
    pub spent: u64,
}

/// 一つのスレッドの記録。スレッドが終わっても、ハンドルが残る間は終了コードを答える。
#[derive(Debug, Save)]
struct Record<T, O> {
    /// 動いている間の kome のスレッド。
    #[save(1)]
    thread: Option<T>,
    /// 終了時に数が 1 になる資源。
    #[save(2)]
    exit: O,
    /// 終わったときの終了コード。
    #[save(3)]
    code: Option<u32>,
    /// 開いているハンドルの数。
    #[save(4)]
    handles: u32,
    /// 走らせる CPU。スレッドが終わっても、ハンドルが残る間は答える (guest/idealproc.golden の `ended.ask`)。
    #[save(5)]
    placement: Placement,
    /// 優先度 (終わった後もハンドルが残る間は答える)。
    #[save(6)]
    priority: Priority,
    /// 覚えて答えるだけの設定 (優先度の上げ方・エラーモードなど)。
    #[save(7)]
    habits: Habits,
    /// 時刻と CPU の時間 (終わった後もハンドルが残る間は答える)。
    #[save(8)]
    life: Lifespan,
    /// 時間を守る仕事 (avrt) に入っている間の、入る前の優先度。
    #[save(9)]
    lent: Option<Priority>,
    /// 説明の UTF-16 の単位 (`SetThreadDescription`)。
    #[save(10, absent = Vec::new())]
    description: Vec<u16>,
}

impl<T, O: Copy> Record<T, O> {
    /// 終わっていてハンドルも無い。
    const fn finished(&self) -> bool {
        self.thread.is_none() && self.handles == 0
    }
}

/// その ID のスレッドの記録が無い (記録を問う操作が拒んだ)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct NotRecorded;

/// スレッドの記録と、次に渡すスレッド ID と、作りかけで取りやめたスレッド。
#[derive(Debug, Save)]
pub(super) struct Records<T: Ord, O> {
    #[save(1)]
    by_id: BTreeMap<u32, Record<T, O>>,
    #[save(2)]
    next_id: u32,
    #[save(3)]
    discarded: BTreeSet<T>,
    /// 新しいスレッドの割り当て (マスクはプロセスのマスク)。
    #[save(4)]
    fresh: Placement,
    /// プロセスの時刻 (最初のスレッドの始まり) と、全てのスレッドが使った CPU の時間。
    #[save(5)]
    life: Lifespan,
}

impl<T: Copy + Ord, O: Copy> Records<T, O> {
    /// 記録が無く、`first` から ID を渡す。
    pub(super) const fn new(first: u32) -> Records<T, O> {
        Records { by_id: BTreeMap::new(), next_id: first, discarded: BTreeSet::new(), fresh: Placement::START, life: Lifespan { created: 0, exited: 0, spent: 0 } }
    }

    /// 次のスレッド ID を渡す (4 ずつ増える)。
    ///
    /// # 契約
    /// - 後: 前に渡した ID の 4 後の ID を返す @test(sake win::records::tests::the_records_follow_a_model_of_threads_and_handles)
    /// - 変える: self.next_id
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self) -> u32)]
    pub(super) const fn mint(&mut self) -> u32 {
        let id = self.next_id;
        self.next_id = id.wrapping_add(4);
        id
    }

    /// 作り終えたスレッドの記録を置く (ハンドルは 0)。
    ///
    /// # 契約
    /// - 前: `id` は [`Records::mint`] が渡した ID @caller
    /// - 後: `id` の記録は動いている `thread`、終了の資源 `exit`、ハンドル 0、走らせる CPU は [`Records::confine`] の置いた割り当て (無ければ [`Placement::START`])、優先度 0、設定は `habits`、始まりは時刻 `now` で、時間を守る仕事には入っていない。最初の記録ならプロセスの始まりも `now` @test(sake win::records::tests::the_records_follow_a_model_of_threads_and_handles)
    /// - 変える: self.by_id, self.life
    ///
    /// 篩型で絞らない: 番号と時刻はどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(&mut Self, u32, T, O, Habits, u64))]
    pub(super) fn open(&mut self, id: u32, thread: T, exit: O, habits: Habits, now: u64) {
        if self.life.created == 0 {
            self.life.created = now;
        }
        self.by_id.insert(id, Record { thread: Some(thread), exit, code: None, handles: 0, placement: self.fresh, priority: Priority::Normal, habits, life: Lifespan { created: now, exited: 0, spent: 0 }, lent: None, description: Vec::new() });
    }

    /// 作りかけで取りやめた (記録を置く前に終わらせた) スレッドを覚える。その終了の知らせは捨てる。
    ///
    /// # 契約
    /// - 後: `thread` を取りやめたスレッドとして覚える @test(a_thread_limit_leaves_the_guest_waiting_for_nobody)
    /// - 変える: self.discarded
    pub(super) fn discard(&mut self, thread: T) {
        self.discarded.insert(thread);
    }

    /// `thread` が取りやめたスレッドなら忘れて真。
    ///
    /// # 契約
    /// - 後: 取りやめたスレッドなら忘れて真、そうでなければ偽 @test(a_thread_limit_leaves_the_guest_waiting_for_nobody)
    /// - 変える: self.discarded
    pub(super) fn take_discarded(&mut self, thread: T) -> bool {
        self.discarded.remove(&thread)
    }

    /// `id` の記録の、動いている kome のスレッド。
    pub(super) fn thread(&self, id: u32) -> Option<T> {
        self.by_id.get(&id).and_then(|record| record.thread)
    }

    /// `id` の終了の資源 (待つもの)。
    ///
    /// # 契約
    /// - 拒む: 記録が無ければ `None`
    /// - 後: 記録があれば終了の資源、無ければ `None` @test(sake win::records::tests::the_records_follow_a_model_of_threads_and_handles)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    pub(super) fn exit(&self, id: u32) -> Option<O> {
        self.by_id.get(&id).map(|record| record.exit)
    }

    /// `id` の終了コード (まだ動いていれば `Ok(None)`)。
    ///
    /// # 契約
    /// - 拒む: 記録が無ければ `NotRecorded`
    /// - 後: 終わったときの終了コード (動いていれば `None`) @test(sake win::records::tests::the_records_follow_a_model_of_threads_and_handles)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    pub(super) fn code(&self, id: u32) -> Result<Option<u32>, NotRecorded> {
        self.by_id.get(&id).map(|record| record.code).ok_or(NotRecorded)
    }

    /// `id` のスレッドを走らせる CPU (終わったスレッドも、記録がある間は答える)。
    ///
    /// # 契約
    /// - 拒む: 記録が無ければ `None`
    /// - 後: 記録があれば走らせる CPU、無ければ `None` @test(sake win::records::tests::the_records_follow_a_model_of_threads_and_handles)
    /// - 変える: self.by_id
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> Option<&mut Placement>)]
    pub(super) fn placement(&mut self, id: u32) -> Option<&mut Placement> {
        self.by_id.get_mut(&id).map(|record| &mut record.placement)
    }

    /// 新しいスレッドの割り当て (マスクはプロセスのマスク)。
    ///
    /// # 契約
    /// - 後: 最後に [`Records::confine`] で置いた割り当て (置いていなければ [`Placement::START`]) @test(sake::guests kernmisc::the_default_host_matches_windows)
    pub(super) const fn fresh(&self) -> Placement {
        self.fresh
    }

    /// プロセスのマスクを `mask` にし、記録のある全てのスレッドを同じマスクへ移す。
    ///
    /// # 契約
    /// - 後: 新しいスレッドと、記録のある全てのスレッドの割り当てのマスクを `mask` にする (望みの CPU は外れたものだけ [`Placement::confine`] の決めた CPU へ移る) @test(sake::guests kernmisc::the_default_host_matches_windows)
    /// - 変える: self.fresh, self.by_id
    pub(super) fn confine(&mut self, mask: Mask) {
        self.fresh.confine(mask);
        for record in self.by_id.values_mut() {
            record.placement.confine(mask);
        }
    }

    /// `id` のスレッドの、覚えて答えるだけの設定 (終わったスレッドも、記録がある間は答える)。
    ///
    /// # 契約
    /// - 拒む: 記録が無ければ `None`
    /// - 後: 記録があればその設定、無ければ `None` @test(sake win::records::tests::the_records_follow_a_model_of_threads_and_handles)
    /// - 変える: self.by_id
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> Option<&mut Habits>)]
    pub(super) fn habits(&mut self, id: u32) -> Option<&mut Habits> {
        self.by_id.get_mut(&id).map(|record| &mut record.habits)
    }

    /// 今ある全ての記録の、優先度を上げないかどうかを `disabled` にする。
    ///
    /// # 契約
    /// - 後: 全ての記録の優先度の上げ方は `disabled` @test(sake::guests procthr::the_default_host_matches_windows)
    /// - 変える: self.by_id
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(&mut Self, bool))]
    pub(super) fn set_boosts_disabled(&mut self, disabled: bool) {
        for record in self.by_id.values_mut() {
            record.habits.set_boost_disabled(disabled);
        }
    }

    /// `id` の優先度。
    ///
    /// # 契約
    /// - 拒む: 記録が無ければ `None`
    /// - 後: 最後に [`Records::set_priority`] で置いた優先度 (置いていなければ 0) @test(sake win::records::tests::the_records_follow_a_model_of_threads_and_handles)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    pub(super) fn priority(&self, id: u32) -> Option<Priority> {
        self.by_id.get(&id).map(|record| record.priority)
    }

    /// `id` の優先度を `priority` にする (終わったスレッドでも)。
    ///
    /// # 契約
    /// - 拒む: 記録が無ければ `None`
    /// - 後: `id` の優先度は `priority` @test(sake win::records::tests::the_records_follow_a_model_of_threads_and_handles)
    /// - 変える: self.by_id
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, u32, Priority) -> Option<()>)]
    pub(super) fn set_priority(&mut self, id: u32, priority: Priority) -> Option<()> {
        self.by_id.get_mut(&id)?.priority = priority;
        Some(())
    }

    /// `id` の説明。
    ///
    /// # 契約
    /// - 拒む: 記録が無ければ `None`
    /// - 後: 最後に [`Records::describe`] で置いた単位 (置いていなければ空) @test(sake::guests threadname::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    pub(super) fn description(&self, id: u32) -> Option<&[u16]> {
        self.by_id.get(&id).map(|record| record.description.as_slice())
    }

    /// `id` の説明を `units` にする (終わったスレッドでも)。
    ///
    /// # 契約
    /// - 拒む: 記録が無ければ `None`
    /// - 後: `id` の説明は `units` @test(sake::guests threadname::the_default_host_matches_windows)
    /// - 変える: self.by_id
    /// - 失敗: 何も変えない
    pub(super) fn describe(&mut self, id: u32, units: Vec<u16>) -> Option<()> {
        self.by_id.get_mut(&id)?.description = units;
        Some(())
    }

    /// 動いているスレッド `id` に CPU の時間 `nanos` (ナノ秒) を付ける。
    ///
    /// # 契約
    /// - 拒む: 記録が無ければ `None`
    /// - 後: `id` とプロセスの使った時間が `nanos` 増える @test(sake win::records::tests::the_records_follow_a_model_of_threads_and_handles)
    /// - 変える: self.by_id, self.life
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号と時間はどの値でも (足し算は端で止まる)
    #[flux_rs::spec(fn(&mut Self, u32, u64) -> Option<()>)]
    pub(super) fn charge(&mut self, id: u32, nanos: u64) -> Option<()> {
        let record = self.by_id.get_mut(&id)?;
        record.life.spent = record.life.spent.saturating_add(nanos);
        self.life.spent = self.life.spent.saturating_add(nanos);
        Some(())
    }

    /// `id` の時刻と CPU の時間 (終わったスレッドも、記録がある間は答える)。
    ///
    /// # 契約
    /// - 拒む: 記録が無ければ `None`
    /// - 後: 記録があれば始まりと終わりの時刻と付けた時間の和、無ければ `None` @test(sake win::records::tests::the_records_follow_a_model_of_threads_and_handles)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    pub(super) fn life(&self, id: u32) -> Option<Lifespan> {
        self.by_id.get(&id).map(|record| record.life)
    }

    /// プロセスの時刻と CPU の時間 (終わって記録の消えたスレッドの分も含む)。
    ///
    /// # 契約
    /// - 後: 最初のスレッドの始まりの時刻と、全てのスレッドに付けた時間の和 @test(sake win::records::tests::the_records_follow_a_model_of_threads_and_handles)
    pub(super) const fn process_life(&self) -> Lifespan {
        self.life
    }

    /// `id` のスレッドが時間を守る仕事に入り、優先度が `priority` になる。
    ///
    /// # 契約
    /// - 拒む: 記録が無ければ `None`
    /// - 後: 優先度は `priority` で、入る前の優先度を覚える (既に入っていれば始めのもの) @test(sake win::records::tests::the_records_follow_a_model_of_threads_and_handles)
    /// - 変える: self.by_id
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, u32, Priority) -> Option<()>)]
    pub(super) fn lend_priority(&mut self, id: u32, priority: Priority) -> Option<()> {
        let record = self.by_id.get_mut(&id)?;
        record.lent.get_or_insert(record.priority);
        record.priority = priority;
        Some(())
    }

    /// `id` のスレッドが時間を守る仕事から抜けた。
    ///
    /// # 契約
    /// - 拒む: 記録が無ければ `None`
    /// - 後: 仕事に入っていれば、その間に置いた優先度によらず、入る前の優先度に戻る @test(sake win::records::tests::the_records_follow_a_model_of_threads_and_handles)
    /// - 変える: self.by_id
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> Option<()>)]
    pub(super) fn return_priority(&mut self, id: u32) -> Option<()> {
        let record = self.by_id.get_mut(&id)?;
        record.priority = record.lent.take().absent(Absent::Omitted, record.priority);
        Some(())
    }

    /// `id` のハンドルを一つ開く。記録が無ければ `None`。
    ///
    /// # 契約
    /// - 拒む: 記録が無ければ `None`
    /// - 後: ハンドルの数を 1 増やす @test(sake win::records::tests::the_records_follow_a_model_of_threads_and_handles)
    /// - 変える: self.by_id
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> Option<()>)]
    pub(super) fn open_handle(&mut self, id: u32) -> Option<()> {
        let record = self.by_id.get_mut(&id)?;
        record.handles = record.handles.saturating_add(1);
        Some(())
    }

    /// `id` のハンドルを一つ閉じる。記録が最後なら消し、返す資源を返す。
    ///
    /// # 契約
    /// - 拒む: 記録が無いか、開いたハンドルが無ければ `NotRecorded`
    /// - 後: ハンドルの数を 1 減らし、スレッドが終わっていてハンドルが無くなれば記録を消して終了の資源を `Ok(Some(_))` で返す @test(sake win::records::tests::the_records_follow_a_model_of_threads_and_handles)
    /// - 変える: self.by_id
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<Option<O>, NotRecorded>)]
    pub(super) fn close(&mut self, id: u32) -> Result<Option<O>, NotRecorded> {
        let record = self.by_id.get_mut(&id).ok_or(NotRecorded)?;
        record.handles = record.handles.checked_sub(1).ok_or(NotRecorded)?;
        Ok(self.sweep(id))
    }

    /// `id` のスレッドが時刻 `now` に `code` で終わった。記録が最後なら消し、返す資源を返す。
    ///
    /// # 契約
    /// - 拒む: 記録が無いか、もう終わっていれば `NotRecorded`
    /// - 後: 終了コードと時刻を覚え、仕事に入ったままなら優先度を入る前のものに戻し (guest/avrtset.golden の ended)、ハンドルが無ければ記録を消して終了の資源を `Ok(Some(_))` で返す @test(sake win::records::tests::the_records_follow_a_model_of_threads_and_handles)
    /// - 変える: self.by_id
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, u32, u32, u64) -> Result<Option<O>, NotRecorded>)]
    pub(super) fn finish(&mut self, id: u32, code: u32, now: u64) -> Result<Option<O>, NotRecorded> {
        let record = self.by_id.get_mut(&id).filter(|record| record.thread.is_some()).ok_or(NotRecorded)?;
        (record.thread, record.code) = (None, Some(code));
        record.life.exited = now;
        record.priority = record.lent.take().absent(Absent::Omitted, record.priority);
        Ok(self.sweep(id))
    }

    /// 終わっていてハンドルも無い `id` の記録を消し、その終了の資源を返す。
    #[flux_rs::spec(fn(&mut Self, u32) -> Option<O>)]
    fn sweep(&mut self, id: u32) -> Option<O> {
        if self.by_id.get(&id).is_some_and(Record::finished) { self.by_id.remove(&id).map(|record| record.exit) } else { None }
    }

    /// プロセスが終わった。記録を全て忘れる (終了の資源はプロセスと一緒に消える)。
    ///
    /// # 契約
    /// - 後: 記録が無い。次に渡す ID と取りやめたスレッドは変えない @test(sake::guests process::the_default_host_matches_windows)
    /// - 変える: self.by_id
    pub(super) fn clear(&mut self) {
        self.by_id.clear();
    }
}

impl Core {
    /// このプロセスの始まった時刻 (FILETIME)。
    ///
    /// # 契約
    /// - 後: 最初のスレッドの始まりの時刻 @test(sake::guests wtsquery::the_default_host_matches_windows)
    #[must_use]
    pub const fn process_created(&self) -> u64 {
        self.records.process_life().created
    }

    /// 番号 `id` のスレッドが動いているか。
    ///
    /// # 契約
    /// - 後: 記録があり、終わっていなければ真 @test(sake::guests avrtset::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[must_use]
    pub fn thread_runs(&self, id: u32) -> bool {
        self.records.thread(id).is_some()
    }

    /// `id` のスレッドが時間を守る仕事に入る ([`Records::lend_priority`])。
    ///
    /// # 契約
    /// - 拒む: 記録が無ければ内部の不変条件の違反
    /// - 後: 優先度は `priority` で、入る前の優先度を覚える @test(sake::guests avrtset::the_default_host_matches_windows)
    /// - 変える: self.records
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, u32, Priority) -> Result<(), End>)]
    pub fn lend_priority(&mut self, id: u32, priority: Priority) -> Result<(), End> {
        self.records.lend_priority(id, priority).ok_or(state("仕事に入るスレッドの記録が無い"))
    }

    /// `id` のスレッドが時間を守る仕事から抜ける ([`Records::return_priority`])。
    ///
    /// # 契約
    /// - 拒む: 記録が無ければ内部の不変条件の違反
    /// - 後: 入る前の優先度に戻る @test(sake::guests avrtset::the_default_host_matches_windows)
    /// - 変える: self.records
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<(), End>)]
    pub fn return_priority(&mut self, id: u32) -> Result<(), End> {
        self.records.return_priority(id).ok_or(state("仕事から抜けるスレッドの記録が無い"))
    }
}

#[cfg(test)]
mod tests {
    use super::{Habits, Lifespan, NotRecorded, Priority, Records};
    use proptest::prelude::*;
    use sake_ordered::BTreeMap;

    /// 記録への操作。
    #[derive(Clone, Copy, Debug)]
    enum Op {
        /// スレッドを作る (ハンドルを開くかどうか)。
        Spawn(bool),
        /// `n` 番目に作ったスレッドのハンドルを開く。
        Open(usize),
        /// 閉じる。
        Close(usize),
        /// 終わる。
        Finish(usize, u32),
        /// 優先度を置く。
        Prioritize(usize, Priority),
        /// CPU の時間を付ける。
        Charge(usize, u64),
        /// 時間を守る仕事に入る。
        Lend(usize, Priority),
        /// 仕事から抜ける。
        Return(usize),
    }

    /// 模型の一つのスレッド: 動いているか、終了コード、ハンドルの数、記録があるか、優先度。
    #[derive(Clone, Copy, Debug)]
    struct Model {
        running: bool,
        code: Option<u32>,
        handles: u32,
        present: bool,
        priority: Priority,
        life: Lifespan,
        lent: Option<Priority>,
    }

    fn op() -> impl Strategy<Value = Op> {
        prop_oneof![any::<bool>().prop_map(Op::Spawn), (0..8usize).prop_map(Op::Open), (0..8usize).prop_map(Op::Close), (0..8usize, any::<u32>()).prop_map(|(at, code)| Op::Finish(at, code)), (0..8usize, prop::sample::select(Priority::ALL.to_vec())).prop_map(|(at, priority)| Op::Prioritize(at, priority)), (0..8usize, any::<u32>()).prop_map(|(at, nanos)| Op::Charge(at, u64::from(nanos))), (0..8usize, prop::sample::select(Priority::ALL.to_vec())).prop_map(|(at, priority)| Op::Lend(at, priority)), (0..8usize).prop_map(Op::Return),]
    }

    proptest! {
        /// 作る・ハンドルを開け閉めする・終わるを任意の順で混ぜても、記録は模型 (スレッドが終わりハンドルも
        /// 無くなったときに一度だけ消え、そのとき終了の資源を返す) と同じに答える。
        #[test]
        fn the_records_follow_a_model_of_threads_and_handles(ops in prop::collection::vec(op(), 0..64)) {
            let mut records: Records<u32, u32> = Records::new(8);
            let mut ids: Vec<u32> = Vec::new();
            let mut model: BTreeMap<u32, Model> = BTreeMap::new();
            let mut spent = 0u64;
            // 時刻は操作の番号 (1 から)。
            for (now, op) in (1u64..).zip(ops) {
                match op {
                    Op::Spawn(handle) => {
                        let id = records.mint();
                        prop_assert_eq!(id, ids.last().map_or(8, |last| last.wrapping_add(4)));
                        // 資源は ID と同じ値にして、返した資源がどの記録のものか分かるようにする。
                        records.open(id, id, id, Habits::START, now);
                        ids.push(id);
                        model.insert(id, Model { running: true, code: None, handles: 0, present: true, priority: Priority::Normal, life: Lifespan { created: now, exited: 0, spent: 0 }, lent: None });
                        if handle {
                            prop_assert_eq!(records.open_handle(id), Some(()));
                            if let Some(entry) = model.get_mut(&id) { entry.handles = 1; }
                        }
                    }
                    Op::Open(at) => {
                        let Some(&id) = ids.get(at) else { continue };
                        let Some(entry) = model.get_mut(&id) else { continue };
                        if entry.present {
                            entry.handles = entry.handles.saturating_add(1);
                            prop_assert_eq!(records.open_handle(id), Some(()));
                        } else {
                            prop_assert_eq!(records.open_handle(id), None);
                        }
                    }
                    Op::Close(at) => {
                        let Some(&id) = ids.get(at) else { continue };
                        let Some(entry) = model.get_mut(&id) else { continue };
                        let got = records.close(id);
                        if entry.present && entry.handles > 0 {
                            entry.handles = entry.handles.saturating_sub(1);
                            let last = !entry.running && entry.handles == 0;
                            entry.present = !last;
                            prop_assert_eq!(got, Ok(last.then_some(id)));
                        } else {
                            prop_assert_eq!(got, Err(NotRecorded));
                        }
                    }
                    Op::Finish(at, code) => {
                        let Some(&id) = ids.get(at) else { continue };
                        let Some(entry) = model.get_mut(&id) else { continue };
                        let got = records.finish(id, code, now);
                        if entry.present && entry.running {
                            entry.running = false;
                            entry.code = Some(code);
                            entry.life.exited = now;
                            entry.priority = entry.lent.take().unwrap_or(entry.priority);
                            let last = entry.handles == 0;
                            entry.present = !last;
                            prop_assert_eq!(got, Ok(last.then_some(id)));
                        } else {
                            prop_assert_eq!(got, Err(NotRecorded));
                        }
                    }
                    Op::Prioritize(at, priority) => {
                        let Some(&id) = ids.get(at) else { continue };
                        let Some(entry) = model.get_mut(&id) else { continue };
                        if entry.present {
                            entry.priority = priority;
                        }
                        prop_assert_eq!(records.set_priority(id, priority), entry.present.then_some(()));
                    }
                    Op::Charge(at, nanos) => {
                        let Some(&id) = ids.get(at) else { continue };
                        let Some(entry) = model.get_mut(&id) else { continue };
                        if entry.present {
                            entry.life.spent = entry.life.spent.saturating_add(nanos);
                            spent = spent.saturating_add(nanos);
                        }
                        prop_assert_eq!(records.charge(id, nanos), entry.present.then_some(()));
                    }
                    Op::Lend(at, priority) => {
                        let Some(&id) = ids.get(at) else { continue };
                        let Some(entry) = model.get_mut(&id) else { continue };
                        if entry.present {
                            entry.lent = entry.lent.or(Some(entry.priority));
                            entry.priority = priority;
                        }
                        prop_assert_eq!(records.lend_priority(id, priority), entry.present.then_some(()));
                    }
                    Op::Return(at) => {
                        let Some(&id) = ids.get(at) else { continue };
                        let Some(entry) = model.get_mut(&id) else { continue };
                        if entry.present {
                            entry.priority = entry.lent.take().unwrap_or(entry.priority);
                        }
                        prop_assert_eq!(records.return_priority(id), entry.present.then_some(()));
                    }
                }
                let first = ids.first().and_then(|id| model.get(id)).map_or(0, |entry| entry.life.created);
                prop_assert_eq!(records.process_life(), Lifespan { created: first, exited: 0, spent });
                for (&id, entry) in &model {
                    prop_assert_eq!(records.life(id), entry.present.then_some(entry.life));
                    prop_assert_eq!(records.placement(id).is_some(), entry.present);
                    prop_assert_eq!(records.habits(id).is_some(), entry.present);
                    prop_assert_eq!(records.priority(id), entry.present.then_some(entry.priority));
                    prop_assert_eq!(records.exit(id), entry.present.then_some(id));
                    prop_assert_eq!(records.code(id).ok(), entry.present.then_some(entry.code));
                    prop_assert_eq!(records.thread(id), (entry.present && entry.running).then_some(id));
                }
            }
        }
    }
}
