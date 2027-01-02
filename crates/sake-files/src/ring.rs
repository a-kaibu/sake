//! 利用者とカーネルが分け合う輪 (Linux の io_uring)。記述子だけを持ち、輪の中身は OS の層が持つ。

use crate::interest::{Interest, Key, Side};
use crate::store::Store;
use crate::table::Target;
use crate::table::READABLE_NOW;
use crate::{Answer, Files, Refusal};

/// `EPOLLET`。起こされるごとに一度知らせる。
const EDGE: u32 = 1 << 31;

/// 起こされた見張り。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Heard {
    /// 見張りの番号。
    pub serial: i32,
    /// 一度だけ起こされ、何が起きたかが分かるなら、その旗。
    pub key: Option<u32>,
}

/// 輪の見張る開いたもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RingWatched {
    /// 開いたものの番号。
    pub description: u64,
    /// 見張りの番号。
    pub serial: i32,
}

impl<S: Store> Files<S> {
    /// 輪を、呼んだ利用者のものとして空いている記述子に開く。`exec` で閉じる。
    ///
    /// # 契約
    /// - 拒む: 空いた記述子が無ければ `Refusal::TooManyOpen`
    /// - 後: 記述子と、輪の番号 @test(uring::rings_behave_like_linux)
    pub fn ring_open(&mut self) -> Answer<(i32, u64)> {
        self.table.ring(self.own.identity)
    }

    /// 記述子の指す輪の番号。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`、輪でなければ `Refusal::NotSupported`
    /// - 後: 開いたときの番号 @test(uring::rings_behave_like_linux)
    pub fn ring_of(&self, fd: i32) -> Answer<u64> {
        match self.table.description(fd)?.target {
            Target::Ring(id) => Ok(id),
            Target::Node(_) | Target::PipeRead(_) | Target::PipeWrite(_) | Target::Fifo { .. } | Target::Socket(_) | Target::Inet(_) | Target::Route(_) | Target::Outside(_) | Target::Counter(_) | Target::Watcher(_) | Target::Notifier(_) | Target::Process(_) | Target::Listener(_) | Target::Terminal { .. } => Err(Refusal::NotSupported.into()),
        }
    }

    /// 輪 `ring` が、開いたものの起こされたことを知り始める。`queued` なら、起こされていなくても一度知らせる。
    ///
    /// # 契約
    /// - 拒む: 輪が無いか、起こされることの無いもの (`Refusal::Invalid`)
    /// - 後: `events` で起こされるたびに [`Files::ring_woken`] が `serial` を返す @test(sake-files ring::tests::a_ring_hears_its_watched)
    pub fn ring_watch(&mut self, ring: u64, RingWatched { description, serial }: RingWatched, events: u32, queued: bool) -> Answer<()> {
        let source = self.source(description)?;
        let interest = Interest { events: events | EDGE, data: u64::from(serial.cast_unsigned()) };
        let now = if queued { u32::MAX } else { 0 };
        self.table.interests_mut(ring)?.set(Key { description, fd: serial }, source, interest, now);
        Ok(())
    }

    /// `ring_watch` を解く。
    ///
    /// # 契約
    /// - 後: `serial` はもう返らない。閉じた輪の見張りは既に無い @test(sake-files ring::tests::a_ring_hears_its_watched)
    pub fn ring_unwatch(&mut self, ring: u64, RingWatched { description, serial }: RingWatched) {
        if let Ok(interests) = self.table.interests_mut(ring) {
            interests.remove(Key { description, fd: serial });
        }
    }

    /// 前に尋ねた後で起こされた見張り。閉じた輪の見張りは無い。
    ///
    /// # 契約
    /// - 拒む: 無し (閉じた輪は空)
    /// - 後: 返した見張りは、次に起こされるまで返らない @test(sake-files ring::tests::a_ring_hears_its_watched)
    pub fn ring_woken(&mut self, ring: u64) -> Vec<Heard> {
        let Ok(interests) = self.table.interests_mut(ring) else { return Vec::new() };
        let mut heard = Vec::new();
        for (data, once) in interests.stirred() {
            if let Ok(serial) = u32::try_from(data) {
                // (全ての旗で起こすもの (端末) は、何が起きたかを言わない)
                heard.push(Heard { serial: serial.cast_signed(), key: once.filter(|&bits| bits != u32::MAX) });
            }
        }
        heard
    }

    /// 輪 `ring` に答えを置いた。その輪を待つものを起こす。
    ///
    /// # 契約
    /// - 後: 輪を読めるのを待つ見張りが起こされる @test(sake-files ring::tests::a_ring_hears_its_watched)
    pub fn ring_posted(&mut self, ring: u64) {
        self.table.wake(ring, Side::Both, READABLE_NOW);
    }

    /// 開いている輪の全て。閉じた輪は並ばない。
    ///
    /// # 契約
    /// - 後: どの記述子も指していない輪は無い @test(uring::rings_behave_like_linux)
    #[must_use]
    pub fn rings(&self) -> Vec<u64> {
        self.table.rings()
    }
}

#[cfg(test)]
mod tests;
