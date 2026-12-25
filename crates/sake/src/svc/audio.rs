//! 音のサンプルの環状の列。互換層が再生した (仮想の時計で消費した) PCM のバイトを積み、ホストの
//! 音声の callback (実時間で呼ばれる) が取り出す。
//!
//! callback の側の [`Ring::pull`] は確保も解放もせず、待たず、止まらない。足りない分は無音
//! (0、8 ビットの PCM なら 0x80) で埋め、足りなかったバイト数を数える (underrun)。容量は作るときに
//! 決め、積む側の [`Ring::push`] は溢れた分を捨てて数える (ホストが取り出さない間に古い音を
//! 溜め込まない)。

/// 固定の容量の環状の列。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ring {
    bytes: Box<[u8]>,
    /// 次に読む位置。
    read: usize,
    /// 入っているバイト数。
    len: usize,
    /// 無音のバイト。
    silence: u8,
    /// 足りずに無音で埋めたバイト数の合計。
    underrun: u64,
    /// 溢れて捨てたバイト数の合計。
    dropped: u64,
}

impl Ring {
    /// 容量 `capacity` バイト、無音のバイト `silence` の列。
    ///
    /// # 契約
    /// - 後: 容量 `capacity` バイト、無音のバイト `silence` の空の列 (数えた量は 0) @test(the_ring_is_a_bounded_queue)
    #[must_use]
    ///
    /// 篩型で絞らない: 容量はどの値でも (確保するだけ)
    #[flux_rs::spec(fn(usize, u8) -> Ring)]
    pub fn new(capacity: usize, silence: u8) -> Ring {
        Ring { bytes: vec![0; capacity].into_boxed_slice(), read: 0, len: 0, silence, underrun: 0, dropped: 0 }
    }

    /// 容量。
    ///
    /// # 契約
    /// - 後: 容量 @test(the_ring_is_a_bounded_queue)
    #[must_use]
    ///
    /// 篩型で絞らない: 容量はどの値でも (欄を返すだけ)
    #[flux_rs::spec(fn(&Self) -> usize)]
    pub fn capacity(&self) -> usize {
        self.bytes.len()
    }

    /// 入っているバイト数。
    ///
    /// # 契約
    /// - 後: 入っているバイト数 (容量以下) @test(the_ring_is_a_bounded_queue)
    #[must_use]
    ///
    /// 篩型で絞らない: 長さは容量以下だが欄の不変条件は型に出せない (new から push・pull の変形を辿るので絞らない)
    #[flux_rs::spec(fn(&Self) -> usize)]
    pub const fn len(&self) -> usize {
        self.len
    }

    /// 空か。
    ///
    /// # 契約
    /// - 後: 空か @test(the_ring_is_a_bounded_queue)
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// 無音で埋めたバイト数の合計。
    ///
    /// # 契約
    /// - 後: 無音で埋めたバイト数の合計 @test(the_ring_is_a_bounded_queue)
    #[must_use]
    ///
    /// 篩型で絞らない: 個数はどの値でも (数えを返すだけ)
    #[flux_rs::spec(fn(&Self) -> u64)]
    pub const fn underrun(&self) -> u64 {
        self.underrun
    }

    /// 溢れて捨てたバイト数の合計。
    ///
    /// # 契約
    /// - 後: 溢れて捨てたバイト数の合計 @test(the_ring_is_a_bounded_queue)
    #[must_use]
    ///
    /// 篩型で絞らない: 個数はどの値でも (数えを返すだけ)
    #[flux_rs::spec(fn(&Self) -> u64)]
    pub const fn dropped(&self) -> u64 {
        self.dropped
    }

    /// 末尾へ積む。入らない分は捨てて数え、積んだバイト数を返す。
    ///
    /// # 契約
    /// - 後: 空きに収まる分だけ末尾へ積み、残りは捨てて数え、積んだバイト数を返す @test(the_ring_is_a_bounded_queue)
    /// - 変える: self.bytes, self.dropped, self.len
    ///
    /// 積んだバイト数は `data` の長さ以下 (空きがなければもっと少ない)
    #[flux_rs::spec(fn(&mut Self, data: &[u8][@n]) -> usize{v: v <= n})]
    pub fn push(&mut self, data: &[u8]) -> usize {
        let room = self.capacity().saturating_sub(self.len);
        let taken = data.len().min(room);
        let capacity = self.capacity();
        for (offset, byte) in data.iter().take(taken).enumerate() {
            let at = self.read.wrapping_add(self.len).wrapping_add(offset).checked_rem(capacity).unwrap_or(0);
            if let Some(slot) = self.bytes.get_mut(at) {
                *slot = *byte;
            }
        }
        self.len = self.len.saturating_add(taken);
        self.dropped = self.dropped.saturating_add(u64::try_from(data.len().saturating_sub(taken)).unwrap_or(u64::MAX));
        taken
    }

    /// 先頭から `out` を埋める (callback の側)。足りない分は無音にして数える。確保しない。
    ///
    /// # 契約
    /// - 後: 先頭から `out` を埋め、足りない分は無音にして数える。確保しない @test(pulling_does_not_allocate)
    /// - 変える: out, self.len, self.read, self.underrun
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (埋めるだけ)
    #[flux_rs::spec(fn(&mut Self, &mut [u8]))]
    pub fn pull(&mut self, out: &mut [u8]) {
        let capacity = self.capacity();
        let mut missing = 0usize;
        for slot in out.iter_mut() {
            if self.len == 0 {
                *slot = self.silence;
                missing = missing.saturating_add(1);
                continue;
            }
            *slot = self.bytes.get(self.read).copied().unwrap_or(self.silence);
            self.read = self.read.wrapping_add(1).checked_rem(capacity).unwrap_or(0);
            self.len = self.len.saturating_sub(1);
        }
        self.underrun = self.underrun.saturating_add(u64::try_from(missing).unwrap_or(u64::MAX));
    }
}
