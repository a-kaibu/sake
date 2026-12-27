//! スレッドごとの列の表。

use kome::ThreadId;
use sake_save::Save;
use sake_winapi::args::Hwnd;

use super::{KeyboardFocus, Queue};

/// スレッドごとのメッセージの列 (スレッドの番号の順)。スレッドは少ないので、番号の順に並べた一つの切れ端に置く (二分探索で
/// 引く)。BTreeMap の葉 (11 個ぶんの場所) や倍ずつ伸びる Vec (初めに 4 個ぶん) と違い、列の大きさ × 使う数に近い場所しか取らない。
#[derive(Debug, Save)]
pub struct Queues<S, F> {
    #[save(1)]
    slots: Vec<(ThreadId, Queue<S, F>)>,
}

impl<S, F: KeyboardFocus> Default for Queues<S, F> {
    fn default() -> Queues<S, F> {
        Queues::new()
    }
}

impl<S, F: KeyboardFocus> Queues<S, F> {
    /// 列の無い表。
    ///
    /// # 契約
    /// - 後: どのスレッドの列も無い @test(sake::messages messages::queues_follow_a_sorted_map)
    #[must_use]
    pub const fn new() -> Queues<S, F> {
        Queues { slots: Vec::new() }
    }

    /// `thread` の場所 (`Ok` はある位置、`Err` は入れる位置)。
    ///
    /// # 契約
    /// - 拒む: `thread` が無ければ `Err` (入れれば番号の順を保つ位置)
    /// - 後: 番号の順に並んだ切れ端の二分探索の答え @test(sake::messages messages::queues_follow_a_sorted_map)
    fn find(&self, thread: ThreadId) -> Result<usize, usize> {
        self.slots.binary_search_by_key(&thread, |(id, _)| *id)
    }

    /// `thread` の列。
    ///
    /// # 契約
    /// - 拒む: 無ければ `None`
    /// - 後: `thread` の列 @test(sake::messages messages::queues_follow_a_sorted_map)
    #[must_use]
    pub fn get(&self, thread: &ThreadId) -> Option<&Queue<S, F>> {
        self.find(*thread).ok().and_then(|at| self.slots.get(at)).map(|(_, queue)| queue)
    }

    /// `thread` の列を書き換えのために貸す。
    ///
    /// # 契約
    /// - 拒む: 無ければ `None`
    /// - 後: `thread` の列 @test(sake::messages messages::queues_follow_a_sorted_map)
    #[flux_rs::spec(fn(&mut Queues<S, F>, &ThreadId) -> Option<&mut Queue<S, F>>)]
    pub fn get_mut(&mut self, thread: &ThreadId) -> Option<&mut Queue<S, F>> {
        let at = self.find(*thread).ok()?;
        self.slots.get_mut(at).map(|(_, queue)| queue)
    }

    /// 入力文脈のメッセージを受けたことのあるスレッドが一つでもあるか ([`Queue::ime_started`])。
    ///
    /// # 契約
    /// - 後: 印のある列があれば真 @test(sake::guests winnls_matches_japanese_windows)
    #[must_use]
    pub fn ime_started(&self) -> bool {
        self.slots.iter().any(|(_, queue)| queue.ime_started)
    }

    /// 列のあるスレッドに `other` の真のものがあるか。
    ///
    /// # 契約
    /// - 後: `other` の真のスレッドの列があれば真 @test(sake::messages messages::queues_follow_a_sorted_map)
    #[must_use]
    pub fn any_thread(&self, other: impl Fn(ThreadId) -> bool) -> bool {
        self.slots.iter().any(|(thread, _)| other(*thread))
    }

    /// `thread` の列があるか。
    ///
    /// # 契約
    /// - 後: `thread` の列があれば真 @test(sake::messages messages::queues_follow_a_sorted_map)
    #[must_use]
    pub fn contains(&self, thread: &ThreadId) -> bool {
        self.find(*thread).is_ok()
    }

    /// `thread` の列を `queue` にする。
    ///
    /// # 契約
    /// - 後: `thread` の列が `queue` (番号の順は保つ)。前の列があればそれを返す @test(sake::messages messages::queues_follow_a_sorted_map)
    #[flux_rs::spec(fn(&mut Queues<S, F>, ThreadId, Queue<S, F>) -> Option<Queue<S, F>>)]
    pub fn insert(&mut self, thread: ThreadId, queue: Queue<S, F>) -> Option<Queue<S, F>> {
        match self.find(thread) {
            Ok(at) => self.slots.get_mut(at).map(|(_, old)| core::mem::replace(old, queue)),
            Err(at) => {
                // 窓を持つスレッドは多くが一つか二つ。初めに二つぶん、その後は一つずつ伸ばす。
                self.slots.reserve_exact(if self.slots.is_empty() { 2 } else { 1 });
                self.slots.insert(at, (thread, queue));
                None
            }
        }
    }

    /// `thread` の列を外す。
    ///
    /// # 契約
    /// - 拒む: 無ければ `None` で何も変えない
    /// - 後: `thread` の列を外して返す (他の順は保つ) @test(sake::messages messages::queues_follow_a_sorted_map)
    #[flux_rs::spec(fn(&mut Queues<S, F>, &ThreadId) -> Option<Queue<S, F>>)]
    pub fn remove(&mut self, thread: &ThreadId) -> Option<Queue<S, F>> {
        let at = self.find(*thread).ok()?;
        Some(self.slots.remove(at).1)
    }

    /// スレッドと列の組 (スレッドの番号の順)。
    ///
    /// # 契約
    /// - 後: 番号の順の組 @test(sake::messages messages::queues_follow_a_sorted_map)
    #[must_use]
    pub fn slots(&self) -> &[(ThreadId, Queue<S, F>)] {
        &self.slots
    }

    /// 壊したウィンドウ `hwnd` を全ての列から忘れる。
    ///
    /// # 契約
    /// - 後: どの列にも `hwnd` 宛ての投函と入力が無く、`hwnd` のフォーカスと二度押しの判定のボタンを外す @test(sake::guests createvis::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Queues<S, F>, Hwnd))]
    pub fn forget_window(&mut self, hwnd: Hwnd) {
        for (_, queue) in &mut self.slots {
            queue.forget_window(hwnd.0);
            if queue.focus.hwnd() == Some(hwnd) {
                queue.focus.leave();
            }
            if queue.click.is_some_and(|click| click.hwnd == hwnd) {
                queue.click = None;
            }
        }
    }
}
