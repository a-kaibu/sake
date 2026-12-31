//! ページの中身の置き場。

use super::*;
mod count;

/// 実体の内容と、実体の頁ごとの書き込みの世代 (翻訳したコードの書き換えの検出に使う)。
pub struct Backings {
    /// 内容の台帳: kome が作った実体のうち、内容を置こうとしたもの全てと、その状態。kome の
    /// [`kome::Effect::BackingReclaimed`] を受けたときにここから引く。台帳に無い実体の回収は内部の不整合。
    pub(super) ledger: BTreeMap<BackingId, Content>,
    /// 実体の領域の中の位置 (台帳で [`Content::Placed`] の実体だけ)。
    pub(super) layout: LinearLayout,
    /// プロセスごとの速い経路の表 (翻訳したブロックが直に引く)。作れなかったプロセスには無い。
    pub(super) tlbs: Tlbs,
    /// 翻訳したコードの元になった実体の頁 (速い経路で書かせない)。
    pub(super) code: CodePages,
    /// (実体、実体の中の頁) ごとの書き込みの数。書いたことの無い頁は 0。
    writes: BTreeMap<(BackingId, u64), u64>,
    /// 見張っている (実体、実体の中の頁) と、それらへの書き込みの数 (つないだブロックの書き換えの検出)。
    /// 見張っている (実体、頁の番号)。順に並べ、重ねない。翻訳の統括は実行のたびに見張りを外して付け直すので、
    /// 外しても容量を手放さない `Vec` に置く (木の集まりは外すたびに節を解放し、API を呼ぶたびに確保した)。
    pub(super) watched: Vec<(BackingId, u64)>,
    pub(super) watch_epoch: u64,
    /// イメージの書き込める節の、最初の書き込みまでの写しのページ。
    pub(super) copies: Copies,
    /// `writes` を変えた回数 (メモリの印の内容の世代)。
    pub(super) writes_changed: u64,
    /// 確保してあるバイト数の合計と、その最大。
    total: u64,
    pub(super) peak: u64,
    /// 参照実行器が最後に命令を読んだ頁 (命令の取り出しの速い道、[`fetch`])。
    pub(super) fetched: fetch::FetchedPages,
    /// 命令の取り出しが覚えた頁を使えず、基準の経路をたどった回数。
    pub(super) fetch_walks: u64,
    /// 領域の中の、どの実体も置いたことの無い後ろの部分 (置くときに 0 で埋め直さない)。
    untouched: untouched::Untouched,
    /// 書き込み時の複製の権限で見せたことのあるプロセス (関数のアクセスが、写す前の書き込みを戻せるように記録する)。
    pub(super) copying: sake_ordered::BTreeSet<ProcessId>,
}

/// 頁の中の最後のバイトの位置 (頁の先頭からの差)。
pub(super) const PAGE_LAST: u64 = (1 << PAGE_BITS) - 1;

/// 実体を置く位置と長さの粒度 (頁)。
pub(super) const PAGE: PageSize = match PageSize::new(1 << PAGE_BITS) {
    Some(page) => page,
    None => panic!("頁の大きさは 2 の冪"),
};

/// ホストのメモリが足りず、実体の内容を確保できなかった。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OutOfHostMemory;

/// 内容の台帳の一項目の状態。台帳に無い実体は、内容を置こうとしたことが無いか、もう回収した。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Content {
    /// 内容を置いてある (領域の中の位置は `layout` が持つ)。
    Placed,
    /// 内容を置けなかった。kome の論理的な実体はあるので、その回収を待つ (回収で項目を消す)。
    Unplaced,
}

/// kome の回収の知らせを台帳に照らした結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reclaimed {
    /// 置いてあった内容を解放した。
    Freed,
    /// 内容を置けなかった実体の項目を消した (解放する内容は無い)。
    Unplaced,
}

/// 台帳に無い実体の回収の知らせ (内容を置こうとしたことが無いか、二度目の回収)。内部の不整合。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnknownBacking;

impl Backings {
    /// 領域の先頭から `capacity` バイトまでに実体を置く。内容を置く領域 ([`Region`]) は実行器が作り、
    /// 実行統括が持つ (領域の型は実行器ごとに決まる)。内容を読み書きするメソッドはそれを借りる。
    ///
    /// # 契約
    /// - 拒む: `kernel` がコードの頁の集まりを発行できなければ (発行した数が溢れる) その誤り
    /// - 後: 領域の先頭から `capacity` バイトまでに実体を置く、空の表 (数も合計も最大も 0)。翻訳したコードの頁の集まりは `kernel` が発行したもので、実行の間は作り直さない @test(backings_count_what_they_hold)
    /// - 失敗: 何も変えない @test(a_table_left_behind_by_another_process_never_writes_to_code_after_a_full_discard)
    #[flux_rs::spec(fn(&mut Kernel, u64) -> Result<Backings, kome::Error>)]
    pub fn new(kernel: &mut Kernel, capacity: u64) -> Result<Backings, kome::Error> {
        let layout = LinearLayout::new(capacity, PAGE);
        let code = kernel.code_pages(PAGE)?;
        Ok(Backings { ledger: BTreeMap::new(), layout, tlbs: Tlbs::default(), code, writes: BTreeMap::new(), watched: Vec::new(), watch_epoch: 0, copies: Copies::default(), writes_changed: 0, total: 0, peak: 0, fetched: fetch::FetchedPages::default(), fetch_walks: 0, untouched: untouched::Untouched::default(), copying: sake_ordered::BTreeSet::new() })
    }

    /// 0 で埋めた `len` バイトの内容を、`backing` のものとして領域 `region` に置く。台帳に項目があれば
    /// (置いたことがあるか、置けずに回収を待っている) 失敗する。
    ///
    /// 置く前に台帳の項目を「置けなかった」で作り、置けたら「置いてある」に切り替える。置けなかったときの
    /// 後始末は新しい確保をせず、その項目が kome の回収を待つ ([`Backings::remove`])。
    ///
    /// # 契約
    /// - 拒む: 台帳にある実体なら `OutOfHostMemory` (何も変えない)。置く場所が無い、領域を伸ばせないか 0 で埋められなければ `OutOfHostMemory` (台帳の項目は置けなかったものとして残る) @test(backings_count_what_they_hold) @test(an_unplaced_backing_waits_for_its_reclaim)
    /// - 後: `len` バイトの 0 の内容を `backing` のものとして置き、台帳で置いてあるものにし、合計と最大を数える @test(backings_count_what_they_hold)
    /// - 失敗: 変えうる region, self.ledger — 台帳には置けなかった項目が残り、回収を待つ。置き場所を戻した後も、伸ばした領域と 0 で埋めた途中は残る (置いていない場所なので見えない) @test(an_unplaced_backing_waits_for_its_reclaim)
    /// - 順序: 台帳の項目を作ってから置き、置けたら切り替える (置けなかった後始末は確保しない) @test(an_unplaced_backing_waits_for_its_reclaim)
    #[flux_rs::spec(fn<R>(&mut Self, &mut R, BackingId, u64) -> Result<(), OutOfHostMemory>)]
    pub fn insert<R: Region + ?Sized>(&mut self, region: &mut R, backing: BackingId, len: u64) -> Result<(), OutOfHostMemory> {
        if self.ledger.contains_key(&backing) {
            return Err(OutOfHostMemory);
        }
        self.ledger.insert(backing, Content::Unplaced);
        if !self.place(region, backing, len) {
            return Err(OutOfHostMemory);
        }
        if let Some(content) = self.ledger.get_mut(&backing) {
            *content = Content::Placed;
        }
        self.total = self.total.saturating_add(len);
        self.peak = self.peak.max(self.total);
        Ok(())
    }

    /// `backing` の `len` バイトの位置を決め、領域を伸ばして 0 で埋める。置けたかを返す。
    ///
    /// # 契約
    /// - 後: 置く場所があり、領域を伸ばして 0 で埋められれば位置を決めて真 (0 で埋め直すのは前に実体を置いたことのある部分だけ)。どれかができなければ位置を戻して偽 @test(an_unplaced_backing_waits_for_its_reclaim) @test(placing_zeroes_only_what_a_backing_touched_before)
    #[flux_rs::spec(fn<R>(&mut Self, &mut R, BackingId, u64) -> bool)]
    fn place<R: Region + ?Sized>(&mut self, region: &mut R, backing: BackingId, len: u64) -> bool {
        let Ok(at) = self.layout.place(backing, len) else { return false };
        let at = at.get();
        // 前に置いてあった実体の内容が残っているので消す (誰も置いたことの無い後ろは伸ばしたときの 0 のまま)。
        // `Result::is_err` を trait object の呼び出しの結果に使うと Flux が止まるので、`match` で見る。
        // trait object のメソッドを閉包の中で呼ぶ (`.map(|end| region.reserve(end))`) と Flux が止まるので、先に取り出す。
        let Some(end) = at.checked_add(len) else {
            self.layout.release(backing);
            return false;
        };
        let placed = match region.reserve(end) {
            Ok(()) => match self.untouched.claim(at, end) {
                Some((touched, touched_len)) => region.zero(touched, touched_len),
                None => true,
            },
            Err(RegionFull) => false,
        };
        if !placed {
            self.layout.release(backing);
        }
        placed
    }

    /// kome が実体を回収した ([`kome::Effect::BackingReclaimed`] を受けたとき)。台帳に照らし、置いてあれば
    /// 内容を解放し、置けなかったものなら項目を消す。
    ///
    /// # Errors
    ///
    /// 台帳に無い実体 (内容を置こうとしたことが無いか、もう回収した)。何も変えない。
    ///
    /// # 契約
    /// - 拒む: 台帳に無い実体なら `UnknownBacking` (何も変えない) @test(backings_count_what_they_hold) @test(an_unplaced_backing_waits_for_its_reclaim)
    /// - 後: 台帳から項目を消す。置いてあった実体なら翻訳したコードの頁・書き込みの数・見張りを忘れ (見張っていた頁があれば見張りの世代を進め)、位置を外して合計から引き `Freed`。置けなかった実体なら `Unplaced` @test(backings_count_what_they_hold) @test(an_unplaced_backing_waits_for_its_reclaim) @test(a_write_counts_exactly_when_it_reaches_a_watched_backing_page)
    /// - 失敗: 何も変えない @test(an_unplaced_backing_waits_for_its_reclaim)
    pub fn remove(&mut self, backing: BackingId) -> Result<Reclaimed, UnknownBacking> {
        let Some(content) = self.ledger.get(&backing).copied() else { return Err(UnknownBacking) };
        self.ledger.remove(&backing);
        match content {
            Content::Unplaced => Ok(Reclaimed::Unplaced),
            Content::Placed => {
                self.code.forget(backing);
                self.writes.retain(|(owner, _), _| *owner != backing);
                self.writes_changed = self.writes_changed.wrapping_add(1);
                let watched = self.watched.len();
                self.watched.retain(|(owner, _)| *owner != backing);
                if self.watched.len() != watched {
                    self.watch_epoch = self.watch_epoch.saturating_add(1);
                }
                if let Some((_, len)) = self.layout.locate(backing) {
                    self.layout.release(backing);
                    self.total = self.total.saturating_sub(len);
                }
                Ok(Reclaimed::Freed)
            }
        }
    }

    /// `process` の `range` に `source` を対応づける (速い経路の表へ知らせる)。
    ///
    /// # 契約
    /// - 拒む: kome の `map` が拒めばそれ (何も変えない) @test(a_page_generation_changes_exactly_when_its_bytes_or_protection_can_differ)
    /// - 後: kome の `map` の後と同じで、速い経路の表へ知らせた @test(a_page_generation_changes_exactly_when_its_bytes_or_protection_can_differ)
    /// - 失敗: 何も変えない @test(a_page_generation_changes_exactly_when_its_bytes_or_protection_can_differ)
    pub fn map(&mut self, kernel: &mut Kernel, process: ProcessId, range: GuestRange, source: MapSource, prot: Prot) -> Result<MapGen, kome::Error> {
        let generation = kome::map_observed(kernel, &mut self.tlbs, process, range, source, prot)?;
        self.note_copying(process, prot);
        Ok(generation)
    }

    /// `process` の `range` の対応を外す (速い経路の表へ知らせる)。外したバイト数。
    ///
    /// # 契約
    /// - 拒む: kome の `unmap` が拒めばそれ (何も変えない) @test(accesses_are_whole_or_change_nothing)
    /// - 後: kome の `unmap` の後と同じで、外したバイト数を返し、外せば速い経路の表へ知らせた @test(accesses_are_whole_or_change_nothing)
    /// - 失敗: 何も変えない @test(accesses_are_whole_or_change_nothing)
    #[flux_rs::spec(fn(&mut Self, &mut Kernel, ProcessId, GuestRange) -> Result<u64, kome::Error>)]
    pub fn unmap(&mut self, kernel: &mut Kernel, process: ProcessId, range: GuestRange) -> Result<u64, kome::Error> {
        kome::unmap_observed(kernel, &mut self.tlbs, process, range)
    }

    /// `process` の `range` の権限を `prot` にする (速い経路の表へ知らせる)。
    ///
    /// # 契約
    /// - 拒む: kome の `protect` が拒めばそれ (何も変えない) @test(a_page_generation_changes_exactly_when_its_bytes_or_protection_can_differ)
    /// - 後: kome の `protect` の後と同じで、変われば速い経路の表へ知らせた @test(a_page_generation_changes_exactly_when_its_bytes_or_protection_can_differ)
    /// - 失敗: 何も変えない @test(a_page_generation_changes_exactly_when_its_bytes_or_protection_can_differ)
    pub fn protect(&mut self, kernel: &mut Kernel, process: ProcessId, range: GuestRange, prot: Prot) -> Result<MapGen, kome::Error> {
        let generation = kome::protect_observed(kernel, &mut self.tlbs, process, range, prot)?;
        self.note_copying(process, prot);
        Ok(generation)
    }

    /// `process` のアドレス空間が無くなった ([`kome::Effect::ProcessExited`]。kome が対応を外した)。
    ///
    /// # 契約
    /// - 後: `process` の速い経路の表を空にしてから捨て、写しのページを忘れる @test(accesses_are_whole_or_change_nothing)
        pub fn exited(&mut self, process: ProcessId) {
        self.tlbs.cleared(process);
        self.tlbs.remove(process);
        self.copies.forget(process);
        self.copying.remove(&process);
    }

    /// `backing` の `offset` から `len` バイトの、領域の中の位置。実体の外へ出るなら `None`。
    pub(super) fn position(&self, backing: BackingId, offset: u64, len: usize) -> Option<u64> {
        let (start, size) = self.layout.locate(backing)?;
        offset.checked_add(len64(len)).filter(|end| *end <= size)?;
        start.get().checked_add(offset)
    }

    /// `backing` の `offset` から `out` の長さだけ領域 `region` から読む。実体の外へ出るなら `false`。
    ///
    /// # 契約
    /// - 後: 実体の中なら `out` の長さだけ読んで真、外へ出れば `out` を書かずに偽 @test(backings_count_what_they_hold)
    #[flux_rs::spec(fn<R>(&Self, &R, BackingId, u64, &mut [u8]) -> bool)]
    pub fn read<R: Region + ?Sized>(&self, region: &R, backing: BackingId, offset: u64, out: &mut [u8]) -> bool {
        self.position(backing, offset, out.len()).is_some_and(|at| region.read(at, out))
    }

    /// `backing` の `offset` から `data` を領域 `region` へ書いて数える。実体の外へ出るなら `false`。
    ///
    /// # 契約
    /// - 後: 実体の中なら `data` を書いて頁の書き込みを数え真、外へ出るか領域へ書けなければ何もせず偽 @test(sake::guests filemapro::the_default_host_matches_windows)
    /// - 順序: 書いてから数える @test(sake::guests filemapro::the_default_host_matches_windows)
    #[flux_rs::spec(fn<R>(&mut Self, &mut R, BackingId, u64, &[u8]) -> bool)]
    pub fn write<R: Region + ?Sized>(&mut self, region: &mut R, backing: BackingId, offset: u64, data: &[u8]) -> bool {
        let Some(at) = self.position(backing, offset, data.len()) else { return false };
        if !region.write(at, data) {
            return false;
        }
        self.wrote(backing, offset, len64(data.len()));
        true
    }
}
