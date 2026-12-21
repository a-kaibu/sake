//! ゲストのメモリの内容と、基準のアクセス経路。
//!
//! 範囲・対応・権限は kome が持ち、内容のバイト列はここ ([`Backings`]) が持つ。全ての実体は、実行器が
//! 用意した一続きの領域 ([`Region`]) の中の、kome の [`LinearLayout`] が決めた重ならない位置に置く
//! (翻訳したブロックの速い経路が、同じ領域を直に読み書きする)。
//! [`Memory`] は、アクセスのたびに [`kome::Kernel::translate`] で実体の中の位置を引く。
//! 一度のアクセスは、範囲の全部が成功するか、何も変えずに失敗するかのどちらかである。

use std::collections::BTreeMap;

use kome::{Access, BackingId, CodePages, GuestRange, Kernel, LinearLayout, MapGen, MapSource, MemFaultKind, PageSize, ProcessId, Prot, SpaceObserver};
use sake_cpu::exec::{self, Bus, Cause, MemFault};

use sake_guestmem::backing::Generation;
use sake_guestmem::backing::MapId;
use sake_guestmem::backing::Stamp;
use sake_guestmem::region::{Region, RegionFull};

use crate::copies::Copies;
use crate::guest::{Va, len64};

mod fetch;
mod untouched;
mod table;
mod through;
use self::through::wanted;
mod tlbs;
use self::tlbs::Tlbs;

/// 実体の内容と、実体の頁ごとの書き込みの世代 (翻訳したコードの書き換えの検出に使う)。
pub struct Backings {
    /// 内容の台帳: kome が作った実体のうち、内容を置こうとしたもの全てと、その状態。kome の
    /// [`kome::Effect::BackingReclaimed`] を受けたときにここから引く。台帳に無い実体の回収は内部の不整合。
    ledger: BTreeMap<BackingId, Content>,
    /// 実体の領域の中の位置 (台帳で [`Content::Placed`] の実体だけ)。
    layout: LinearLayout,
    /// プロセスごとの速い経路の表 (翻訳したブロックが直に引く)。作れなかったプロセスには無い。
    tlbs: Tlbs,
    /// 翻訳したコードの元になった実体の頁 (速い経路で書かせない)。
    code: CodePages,
    /// (実体、実体の中の頁) ごとの書き込みの数。書いたことの無い頁は 0。
    writes: BTreeMap<(BackingId, u64), u64>,
    /// 見張っている (実体、実体の中の頁) と、それらへの書き込みの数 (つないだブロックの書き換えの検出)。
    /// 見張っている (実体、頁の番号)。順に並べ、重ねない。翻訳の統括は実行のたびに見張りを外して付け直すので、
    /// 外しても容量を手放さない `Vec` に置く (木の集まりは外すたびに節を解放し、API を呼ぶたびに確保した)。
    watched: Vec<(BackingId, u64)>,
    watch_epoch: u64,
    /// イメージの書き込める節の、最初の書き込みまでの写しのページ。
    copies: Copies,
    /// `writes` を変えた回数 (メモリの印の内容の世代)。
    writes_changed: u64,
    /// 確保してあるバイト数の合計と、その最大。
    total: u64,
    peak: u64,
    /// 参照実行器が最後に命令を読んだ頁 (命令の取り出しの速い道、[`fetch`])。
    fetched: Option<fetch::Fetched>,
    /// 命令の取り出しが覚えた頁を使えず、基準の経路をたどった回数。
    fetch_walks: u64,
    /// 領域の中の、どの実体も置いたことの無い後ろの部分 (置くときに 0 で埋め直さない)。
    untouched: untouched::Untouched,
}

use sake_guestmem::{PAGE_BITS, Page};
/// 頁の中の最後のバイトの位置 (頁の先頭からの差)。
const PAGE_LAST: u64 = (1 << PAGE_BITS) - 1;
/// 実体を置く位置と長さの粒度 (頁)。
const PAGE: PageSize = match PageSize::new(1 << PAGE_BITS) {
    Some(page) => page,
    None => panic!("頁の大きさは 2 の冪"),
};

/// ホストのメモリが足りず、実体の内容を確保できなかった。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OutOfHostMemory;

/// 内容の台帳の一項目の状態。台帳に無い実体は、内容を置こうとしたことが無いか、もう回収した。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Content {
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
    /// - 変える: kernel
    /// - 失敗: 何も変えない @test(a_table_left_behind_by_another_process_never_writes_to_code_after_a_full_discard)
    ///
    /// 篩型で絞らない: 大きさはどの値でも (確保するだけ)
    #[flux_rs::spec(fn(&mut Kernel, u64) -> Result<Backings, kome::Error>)]
    pub fn new(kernel: &mut Kernel, capacity: u64) -> Result<Backings, kome::Error> {
        let layout = LinearLayout::new(capacity, PAGE);
        let code = kernel.code_pages(PAGE)?;
        Ok(Backings { ledger: BTreeMap::new(), layout, tlbs: Tlbs(BTreeMap::new()), code, writes: BTreeMap::new(), watched: Vec::new(), watch_epoch: 0, copies: Copies::default(), writes_changed: 0, total: 0, peak: 0, fetched: None, fetch_walks: 0, untouched: untouched::Untouched::default() })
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
    /// - 変える: region, self.layout, self.ledger, self.peak, self.total, self.untouched
    /// - 失敗: 変えうる region, self.ledger — 台帳には置けなかった項目が残り、回収を待つ。置き場所を戻した後も、伸ばした領域と 0 で埋めた途中は残る (置いていない場所なので見えない) @test(an_unplaced_backing_waits_for_its_reclaim)
    /// - 順序: 台帳の項目を作ってから置き、置けたら切り替える (置けなかった後始末は確保しない) @test(an_unplaced_backing_waits_for_its_reclaim)
    ///
    /// 篩型で絞らない: 位置と大きさはどの値でも (実体の中の区間を辿るだけ)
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
    /// - 変える: region, self.layout, self.untouched
    ///
    /// 篩型で絞らない: 位置と大きさはどの値でも (実体の中の区間を辿るだけ)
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
    /// - 変える: self.code, self.layout, self.ledger, self.total, self.watch_epoch, self.watched, self.writes, self.writes_changed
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
    /// - 変える: kernel, self.tlbs
    /// - 失敗: 何も変えない @test(a_page_generation_changes_exactly_when_its_bytes_or_protection_can_differ)
    pub fn map(&mut self, kernel: &mut Kernel, process: ProcessId, range: GuestRange, source: MapSource, prot: Prot) -> Result<MapGen, kome::Error> {
        kome::map_observed(kernel, &mut self.tlbs, process, range, source, prot)
    }

    /// `process` の `range` の対応を外す (速い経路の表へ知らせる)。外したバイト数。
    ///
    /// # 契約
    /// - 拒む: kome の `unmap` が拒めばそれ (何も変えない) @test(accesses_are_whole_or_change_nothing)
    /// - 後: kome の `unmap` の後と同じで、外したバイト数を返し、外せば速い経路の表へ知らせた @test(accesses_are_whole_or_change_nothing)
    /// - 変える: kernel, self.tlbs
    /// - 失敗: 何も変えない @test(accesses_are_whole_or_change_nothing)
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, &mut Kernel, ProcessId, GuestRange) -> Result<u64, kome::Error>)]
    pub fn unmap(&mut self, kernel: &mut Kernel, process: ProcessId, range: GuestRange) -> Result<u64, kome::Error> {
        kome::unmap_observed(kernel, &mut self.tlbs, process, range)
    }

    /// `process` の `range` の権限を `prot` にする (速い経路の表へ知らせる)。
    ///
    /// # 契約
    /// - 拒む: kome の `protect` が拒めばそれ (何も変えない) @test(a_page_generation_changes_exactly_when_its_bytes_or_protection_can_differ)
    /// - 後: kome の `protect` の後と同じで、変われば速い経路の表へ知らせた @test(a_page_generation_changes_exactly_when_its_bytes_or_protection_can_differ)
    /// - 変える: kernel, self.tlbs
    /// - 失敗: 何も変えない @test(a_page_generation_changes_exactly_when_its_bytes_or_protection_can_differ)
    pub fn protect(&mut self, kernel: &mut Kernel, process: ProcessId, range: GuestRange, prot: Prot) -> Result<MapGen, kome::Error> {
        kome::protect_observed(kernel, &mut self.tlbs, process, range, prot)
    }

    /// 写しのページの表 (`VirtualQuery` が読む)。
    ///
    /// # 契約
    /// - 後: 写しのページの表 @test(sake::guests imgwrite::the_default_host_matches_windows)
    #[must_use]
    pub const fn copies(&self) -> &Copies {
        &self.copies
    }

    /// `process` の、基底 `base`・内容の実体 `backing` のイメージの書くまでの写しのページ (立ったビット) を覚える。
    ///
    /// # 契約
    /// - 前: 立ったビットのページはイメージの置いたページ @caller
    /// - 後: そのページは書いていない写し @test(sake::guests imgwrite::the_default_host_matches_windows)
    /// - 変える: self.copies
    ///
    /// 篩型で絞らない: 位置と大きさはどの値でも (実体の中の区間を辿るだけ)
    #[flux_rs::spec(fn(&mut Self, ProcessId, BackingId, u32, Vec<u64>))]
    pub fn defer_copies(&mut self, process: ProcessId, backing: BackingId, base: u32, unwritten: Vec<u64>) {
        self.copies.defer(process, backing, base, unwritten);
    }

    /// `process` のアドレス空間が無くなった ([`kome::Effect::ProcessExited`]。kome が対応を外した)。
    ///
    /// # 契約
    /// - 後: `process` の速い経路の表を空にしてから捨て、写しのページを忘れる @test(accesses_are_whole_or_change_nothing)
    /// - 変える: self.copies, self.tlbs
        pub fn exited(&mut self, process: ProcessId) {
        self.tlbs.cleared(process);
        self.tlbs.0.remove(&process);
        self.copies.forget(process);
    }

    /// `backing` の `offset` から `len` バイトの、領域の中の位置。実体の外へ出るなら `None`。
    ///
    /// # 契約
    /// - 拒む: 置いていない実体か、実体の外へ出れば `None`
    /// - 後: 実体の `offset` の、領域の中の位置
    ///
    /// 篩型で絞らない: 位置と大きさはどの値でも (実体の中の区間を辿るだけ)
    #[flux_rs::spec(fn(&Self, BackingId, u64, usize) -> Option<u64>)]
    fn position(&self, backing: BackingId, offset: u64, len: usize) -> Option<u64> {
        let (start, size) = self.layout.locate(backing)?;
        offset.checked_add(len64(len)).filter(|end| *end <= size)?;
        start.get().checked_add(offset)
    }

    /// `backing` の `offset` から `out` の長さだけ領域 `region` から読む。実体の外へ出るなら `false`。
    ///
    /// # 契約
    /// - 後: 実体の中なら `out` の長さだけ読んで真、外へ出るか領域が読めなければ偽 (`out` は書かない)
    /// - 変える: out
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
    #[flux_rs::spec(fn<R>(&Self, &R, BackingId, u64, &mut [u8]) -> bool)]
    fn read<R: Region + ?Sized>(&self, region: &R, backing: BackingId, offset: u64, out: &mut [u8]) -> bool {
        self.position(backing, offset, out.len()).is_some_and(|at| region.read(at, out))
    }

    /// `backing` の `offset` から `data` を領域 `region` へ書いて数える。実体の外へ出るなら `false`。
    ///
    /// # 契約
    /// - 後: 実体の中なら `data` を書いて頁の書き込みを数え真、外へ出るか領域へ書けなければ何もせず偽
    /// - 変える: region, self.watch_epoch, self.writes, self.writes_changed
    /// - 順序: 書いてから数える
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
    #[flux_rs::spec(fn<R>(&mut Self, &mut R, BackingId, u64, &[u8]) -> bool)]
    fn write<R: Region + ?Sized>(&mut self, region: &mut R, backing: BackingId, offset: u64, data: &[u8]) -> bool {
        let Some(at) = self.position(backing, offset, data.len()) else { return false };
        if !region.write(at, data) {
            return false;
        }
        self.wrote(backing, offset, len64(data.len()));
        true
    }

    /// 同時に確保していたバイト数の最大。
    ///
    /// # 契約
    /// - 後: 同時に置いていたバイト数の最大 @test(backings_count_what_they_hold)
    #[must_use]
    ///
    /// 篩型で絞らない: 個数はどの値でも (数えを返すだけ)
    #[flux_rs::spec(fn(&Self) -> u64)]
    pub const fn peak_bytes(&self) -> u64 {
        self.peak
    }

    /// 領域 `region` の中の `backing` の内容の全体を `contents` にする (長さが違えば `false`)。
    ///
    /// # 契約
    /// - 後: 置いてある実体で長さが同じなら全体を `contents` にして数え真、そうでなければ何もせず偽 @test(backings_count_what_they_hold)
    /// - 変える: region, self.watch_epoch, self.writes, self.writes_changed
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
    #[flux_rs::spec(fn<R>(&mut Self, &mut R, BackingId, &[u8]) -> bool)]
    pub fn fill<R: Region + ?Sized>(&mut self, region: &mut R, backing: BackingId, contents: &[u8]) -> bool {
        self.layout.locate(backing).is_some_and(|(_, len)| len == len64(contents.len())) && self.write(region, backing, 0, contents)
    }

    /// `backing` の `offset` から `len` バイトを書いたことを数える。
    ///
    /// # 契約
    /// - 後: 0 バイトなら何もしない。そうでなければ範囲にかかる実体の頁ごとに書き込みの数を一つ増やし、見張っている頁なら見張りの数も増やす
    /// - 変える: self.watch_epoch, self.writes, self.writes_changed
    ///
    /// 篩型で絞らない: 位置と大きさはどの値でも (実体の中の区間を辿るだけ)
    #[flux_rs::spec(fn(&mut Self, BackingId, u64, u64))]
    fn wrote(&mut self, backing: BackingId, offset: u64, len: u64) {
        if len == 0 {
            return;
        }
        let last = offset.saturating_add(len.saturating_sub(1)) >> PAGE_BITS;
        for page in (offset >> PAGE_BITS)..=last {
            let count = self.writes.entry((backing, page)).or_insert(0);
            *count = count.saturating_add(1);
            self.writes_changed = self.writes_changed.wrapping_add(1);
            if self.watched.binary_search(&(backing, page)).is_ok() {
                self.watch_epoch = self.watch_epoch.saturating_add(1);
            }
        }
    }

    /// `backing` の `offset` から `len` バイトにかかる頁の書き込みの数の和。
    ///
    /// # 契約
    /// - 後: 範囲にかかる実体の頁の書き込みの数の和 (上限で止まる)
    ///
    /// 篩型で絞らない: 位置と大きさはどの値でも (実体の中の区間を辿るだけ)
    #[flux_rs::spec(fn(&Self, BackingId, u64, u64) -> u64)]
    fn written(&self, backing: BackingId, offset: u64, len: u64) -> u64 {
        let last = offset.saturating_add(len.saturating_sub(1)) >> PAGE_BITS;
        self.writes.range((backing, offset >> PAGE_BITS)..=(backing, last)).map(|(_, count)| *count).fold(0, u64::saturating_add)
    }

    /// 置いてある実体の数。
    ///
    /// # 契約
    /// - 後: 置いてある実体の数 @test(backings_count_what_they_hold)
    #[must_use]
    ///
    /// 篩型で絞らない: 個数はどの値でも (数えを返すだけ)
    #[flux_rs::spec(fn(&Self) -> usize)]
    pub fn len(&self) -> usize {
        self.layout.len()
    }

    /// 置けずに kome の回収を待っている実体の数。
    ///
    /// # 契約
    /// - 後: 台帳で置けなかったものの数 @test(an_unplaced_backing_waits_for_its_reclaim)
    #[must_use]
    ///
    /// 篩型で絞らない: 個数はどの値でも (数えを返すだけ)
    #[flux_rs::spec(fn(&Self) -> usize)]
    pub fn unplaced(&self) -> usize {
        self.ledger.values().filter(|content| **content == Content::Unplaced).count()
    }

    /// 台帳が空か (置いてある実体も、回収を待つ置けなかった実体も無い)。
    ///
    /// # 契約
    /// - 後: 台帳に項目が一つも無ければ真 @test(backings_count_what_they_hold) @test(an_unplaced_backing_waits_for_its_reclaim)
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.ledger.is_empty()
    }

    /// 確保してあるバイト数の合計。
    ///
    /// # 契約
    /// - 後: 置いてある実体のバイト数の合計 @test(backings_count_what_they_hold)
    #[must_use]
    ///
    /// 篩型で絞らない: 個数はどの値でも (数えを返すだけ)
    #[flux_rs::spec(fn(&Self) -> u64)]
    pub const fn total_bytes(&self) -> u64 {
        self.total
    }
}

/// メモリの経路そのものの障害。ゲストのアクセスの失敗 ([`MemFault`]) とは別である。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemoryBroken {
    /// kome が失敗を返した。
    Kernel(kome::Error),
    /// kome が指した実体の内容が無い、または短い。
    MissingContents(BackingId),
    /// 速い経路の表が当てた線形領域の位置を、領域が読み書きできない。
    TableOutsideRegion,
}

/// `process` の頁 `page` に見えている実体の部分を (実体、実体の中の位置、バイト数) で順に `each` へ渡す
/// ([`Memory`] の借りと別に呼べるように、kome とプロセスだけを借りる)。
///
/// # 契約
/// - 拒む: kome がこのプロセスを知らなければそれ
/// - 後: 頁に見えている実体の部分を、アドレスの順に (実体、実体の中の位置、バイト数) で `each` へ渡した
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 頁はどの値でも (表を辿るだけ)
#[flux_rs::spec(fn<F>(&Kernel, ProcessId, u32, F) -> Result<(), kome::Error>)]
fn pieces_of<F: FnMut(BackingId, u64, u64)>(kernel: &Kernel, process: ProcessId, page: u32, mut each: F) -> Result<(), kome::Error> {
    let first = u64::from(page) << PAGE_BITS;
    let last = first.saturating_add(PAGE_LAST);
    let mut at = first;
    while at <= last {
        let next = kernel.next_mapping(process, kome::GuestAddr::new(at))?;
        let Some(mapping) = next.filter(|mapping| mapping.range().start().get() <= last) else { break };
        let start = mapping.range().start().get().max(at);
        let end = mapping.range().last().get().min(last);
        if let kome::MapSource::Backing { backing, offset } = mapping.source() {
            let skipped = start.saturating_sub(mapping.range().start().get());
            each(backing, offset.get().saturating_add(skipped), end.saturating_sub(start).saturating_add(1));
        }
        at = end.saturating_add(1);
    }
    Ok(())
}

/// 一つのプロセスのメモリへのアクセス。
pub struct Memory<'a> {
    kernel: &'a Kernel,
    process: ProcessId,
    backings: &'a mut Backings,
    region: &'a mut dyn Region,
    /// 領域の先頭の、翻訳したブロックの記憶の中の番地 (ブロックを動かす実行器のときだけ。速い経路が使う)。
    blocks: Option<u32>,
    /// コードの頁を守る者: 実行器の実行の中なら、その実行の実行権 (kome は、他の実行があれば守らない)。
    by: kome::Translator<'a>,
    broken: Option<MemoryBroken>,
    /// 最後に失敗したゲストのアクセスの、kome から見た理由 (実行器の止まった理由として返す)。
    fault: Option<kome::MemFault>,
}

/// アクセスの向き。
enum Transfer<'a> {
    /// 権限の確認だけ。
    Probe,
    Load(&'a mut [u8]),
    Store(&'a [u8]),
}

impl<'a> Memory<'a> {
    /// `process` のメモリへの、実体の表 `backings` と内容の領域 `region` を通したアクセスを作る。
    ///
    /// # 契約
    /// - 後: `process` のメモリへの、障害も失敗も無いアクセス (`backings` と `region` を借りたまま返し、それらを通して書く) @test(accesses_are_whole_or_change_nothing)。`process` の速い経路の表は、`kernel` の今のアドレス空間と翻訳したコードの頁の集まりに合わせてある (アクセスの間は `kernel` を借りているので変わらない) @test(a_table_left_behind_by_another_process_never_writes_to_code_after_a_full_discard) @test(a_change_the_table_was_not_told_about_is_dropped_before_the_next_access)
    /// - 変える: backings, region
    pub fn new(kernel: &'a Kernel, process: ProcessId, backings: &'a mut Backings, region: &'a mut dyn Region) -> Memory<'a> {
        let Backings { tlbs, code, .. } = &mut *backings;
        if let Some(tlb) = tlbs.table(process) {
            tlb.sync(kernel, code);
        }
        Memory { kernel, process, backings, region, blocks: None, by: kome::Translator::Idle, fault: None, broken: None }
    }

    /// 翻訳したブロックに速い経路を開く: 領域の先頭の、ブロックの記憶の中の番地 `base` を覚える
    /// (`None` なら開かない)。領域はこのアクセスの間は伸びない (伸ばすのは互換層の実体の置き場で、
    /// 実行器の実行の外)。
    ///
    /// # 契約
    /// - 後: 速い経路の領域の先頭を `base` にしたアクセス @test(the_fast_path_opens_only_with_the_base_the_executor_gives)
    /// - 変える: なし
    #[must_use]
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(Self, Option<u32>) -> Memory)]
    pub const fn with_blocks(mut self, base: Option<u32>) -> Self {
        self.blocks = base;
        self
    }

    /// このアクセスを、実行権 `permit` の実行の中のものにする。翻訳したコードの頁を守るとき、kome はその実行の
    /// 他に実行があれば拒む (実行の外のアクセスは、実行が一つでもあれば守れない)。
    ///
    /// # 契約
    /// - 前: `permit` は `process` のスレッドの、今貸し出されている実行権 @caller
    /// - 後: コードの頁を `permit` の実行の中から守るアクセス @test(code_is_protected_from_inside_the_run_that_translates_it)
    /// - 変える: なし
    #[must_use]
    pub const fn in_run(mut self, permit: &'a kome::RunPermit) -> Self {
        self.by = kome::Translator::Run(permit);
        self
    }

    /// 経路そのものの障害が起きていれば、それを返す。起きたアクセスは fault として返っている。
    ///
    /// # 契約
    /// - 拒む: 経路の障害が起きていなければ `None` @test(accesses_are_whole_or_change_nothing)
    /// - 後: 最初に起きた経路の障害 @test(accesses_are_whole_or_change_nothing)
    #[must_use]
    pub const fn broken(&self) -> Option<MemoryBroken> {
        self.broken
    }

    /// 最後に失敗したゲストのアクセスの、kome から見た理由。
    ///
    /// # 契約
    /// - 拒む: ゲストのアクセスが失敗していなければ `None` @test(accesses_are_whole_or_change_nothing)
    /// - 後: 最後に失敗したアクセスの、kome から見た理由 @test(accesses_are_whole_or_change_nothing)
    #[must_use]
    pub const fn fault(&self) -> Option<kome::MemFault> {
        self.fault
    }

    /// 頁 `page` に見えている実体の部分を (実体、実体の中の位置、バイト数) で順に `each` へ渡す。
    /// kome がこのプロセスを知らなければ失敗する。
    ///
    /// # 契約
    /// - 拒む: kome がこのプロセスを知らなければそれ
    /// - 後: 頁に見えている実体の部分を、アドレスの順に (実体、実体の中の位置、バイト数) で `each` へ渡した
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 頁はどの値でも (pieces_of へ渡すだけ)
    #[flux_rs::spec(fn<F>(&Self, u32, F) -> Result<(), kome::Error>)]
    fn pieces<F: FnMut(BackingId, u64, u64)>(&self, page: u32, each: F) -> Result<(), kome::Error> {
        pieces_of(self.kernel, self.process, page, each)
    }

    /// 頁 `page` の全体が一つのマッピングで一つの実体の一続きの区間に見えていれば、その実体・位置・
    /// 権限。
    ///
    /// # 契約
    /// - 拒む: 頁の全体が一つのマッピングの一つの実体の区間でなければ `None`
    /// - 後: その実体・実体の中の位置・読み書き実行の権限のビット
    ///
    /// 篩型で絞らない: 頁はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, u32) -> Option<MapId>)]
    fn page_mapping(&self, page: u32) -> Option<MapId> {
        let first = u64::from(page) << PAGE_BITS;
        let last = first.saturating_add(PAGE_LAST);
        let mapping = self.kernel.mapping_at(self.process, kome::GuestAddr::new(first)).ok().flatten()?;
        let range = mapping.range();
        if range.last().get() < last {
            return None;
        }
        let kome::MapSource::Backing { backing, offset } = mapping.source() else { return None };
        let offset = offset.get().checked_add(first.checked_sub(range.start().get())?)?;
        let backing = (u64::from(backing.slot()) << 32) | u64::from(backing.generation());
        let prot = mapping.prot();
        let mut bits = 0u8;
        for (access, bit) in [(Access::Read, 1u8), (Access::Write, 2), (Access::Execute, 4)] {
            if prot.allows(access) {
                bits |= bit;
            }
        }
        Some(MapId::Page { backing, offset, prot: bits })
    }

    /// # 契約
    /// - 後: 経路の障害をまだ覚えていなければ覚え、そのアドレスの「無い」の fault を返す
    /// - 変える: self.broken
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, MemoryBroken, u32, exec::Access) -> MemFault)]
    fn fail(&mut self, broken: MemoryBroken, addr: u32, access: exec::Access) -> MemFault {
        self.broken.get_or_insert(broken);
        MemFault { addr, access, cause: Cause::NotPresent }
    }

    /// `addr` から `len` バイトを、マッピングの境界ごとに区切ってたどる。
    ///
    /// # 契約
    /// - 拒む: 32 ビットを越えるか、kome が見えない・許さないと答えれば、その理由を覚えて fault。kome の失敗か実体の内容が無ければ障害を覚えて fault
    /// - 後: マッピングの境ごとに区切って、範囲の全てを確かめるか読むか書いた
    /// - 変える: self.backings, self.broken, self.fault, self.region
    /// - 失敗: 変えうる self.backings, self.broken, self.fault, self.region — 前の部分を読み書きした後で止まる (呼ぶ側は確かめだけを先に回す)
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, u32, usize, exec::Access, Transfer) -> Result<(), MemFault>)]
    fn walk(&mut self, addr: u32, len: usize, access: exec::Access, mut transfer: Transfer<'_>) -> Result<(), MemFault> {
        let wanted = wanted(access);
        let mut done = 0usize;
        while done < len {
            let rest = len.saturating_sub(done);
            // 32 ビットを越えた先には何も無い。越えたアドレスは kome が「マッピングなし」と答える。
            let at = u64::from(addr).saturating_add(len64(done));
            let fault_addr = u32::try_from(at).unwrap_or(u32::MAX);
            let Some(range) = kome::GuestRange::new(kome::GuestAddr::new(at), len64(rest)) else {
                self.fault = Some(kome::MemFault::new(kome::GuestAddr::new(at), MemFaultKind::Unmapped));
                return Err(MemFault { addr: fault_addr, access, cause: Cause::NotPresent });
            };
            let span = match self.kernel.translate(self.process, range, wanted) {
                Ok(Ok(span)) => span,
                Ok(Err(fault)) => {
                    self.fault = Some(fault);
                    let cause = match fault.kind() {
                        MemFaultKind::Unmapped | MemFaultKind::Reserved => Cause::NotPresent,
                        MemFaultKind::Denied => Cause::Protection,
                    };
                    return Err(MemFault { addr: fault_addr, access, cause });
                }
                Err(error) => return Err(self.fail(MemoryBroken::Kernel(error), fault_addr, access)),
            };
            let piece = usize::try_from(span.bytes()).unwrap_or(usize::MAX).min(rest);
            let missing = MemoryBroken::MissingContents(span.backing());
            let (backing, offset) = (span.backing(), span.offset().get());
            let until = done.saturating_add(piece);
            let moved = match &mut transfer {
                Transfer::Probe => self.backings.position(backing, offset, piece).is_some(),
                Transfer::Load(out) => out.get_mut(done..until).is_some_and(|target| self.backings.read(&*self.region, backing, offset, target)),
                Transfer::Store(data) => data.get(done..until).is_some_and(|source| self.backings.write(&mut *self.region, backing, offset, source)),
            };
            if !moved {
                return Err(self.fail(missing, fault_addr, access));
            }
            if let Transfer::Store(_) = transfer {
                self.backings.copies.wrote(backing, offset, piece);
            }
            done = until;
        }
        Ok(())
    }

    /// `addr` から `len` バイトへ `access` できるかを確かめる。内容は読まない。
    ///
    /// # 契約
    /// - 拒む: 範囲のどこかが見えないか `access` を許さなければ fault @test(accesses_are_whole_or_change_nothing)
    /// - 後: 範囲の全てへ `access` できる (内容は読まない) @test(accesses_are_whole_or_change_nothing)
    /// - 変える: self.backings, self.broken, self.fault, self.region
    /// - 失敗: 変えうる self.broken, self.fault — 理由か障害を覚える @test(accesses_are_whole_or_change_nothing)
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, Va, usize, exec::Access) -> Result<(), MemFault>)]
    pub fn probe(&mut self, addr: Va, len: usize, access: exec::Access) -> Result<(), MemFault> {
        let wanted = wanted(access);
        if self.through_table(addr.get(), len, wanted, &mut Transfer::Probe) {
            return Ok(());
        }
        self.walk(addr.get(), len, access, Transfer::Probe)
    }

    /// `addr` から `out` の長さだけ読む。
    ///
    /// # 契約
    /// - 拒む: 範囲のどこかが見えないか読めなければ fault (`out` は書かない) @test(accesses_are_whole_or_change_nothing)
    /// - 後: `out` の長さだけ読んだ (同じ実体の別名の頁も同じ内容) @test(accesses_are_whole_or_change_nothing)
    /// - 変える: out, self.backings, self.broken, self.fault, self.region
    /// - 失敗: 変えうる self.broken, self.fault — 理由か障害を覚える。`out` は書かない @test(accesses_are_whole_or_change_nothing)
    /// - 順序: 全てを確かめてから読む @test(accesses_are_whole_or_change_nothing)
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, Va, &mut [u8]) -> Result<(), MemFault>)]
    pub fn read(&mut self, addr: Va, out: &mut [u8]) -> Result<(), MemFault> {
        if self.through_table(addr.get(), out.len(), Access::Read, &mut Transfer::Load(&mut *out)) {
            return Ok(());
        }
        self.walk(addr.get(), out.len(), exec::Access::Read, Transfer::Probe)?;
        self.walk(addr.get(), out.len(), exec::Access::Read, Transfer::Load(out))?;
        self.remember(addr.get(), out.len(), false);
        Ok(())
    }

    /// `addr` から `data` を書く。
    ///
    /// # 契約
    /// - 拒む: 範囲のどこかが見えないか書けなければ fault (何も書かない) @test(accesses_are_whole_or_change_nothing)
    /// - 後: `data` を全て書き、頁の書き込みを数えた @test(a_write_counts_exactly_when_it_reaches_a_watched_backing_page)
    /// - 変える: self.backings, self.broken, self.fault, self.region
    /// - 失敗: 変えうる self.broken, self.fault — 理由か障害を覚える。内容は変えない @test(accesses_are_whole_or_change_nothing)
    /// - 順序: 全てを確かめてから書く @test(accesses_are_whole_or_change_nothing)
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, Va, &[u8]) -> Result<(), MemFault>)]
    pub fn write(&mut self, addr: Va, data: &[u8]) -> Result<(), MemFault> {
        if self.through_table(addr.get(), data.len(), Access::Write, &mut Transfer::Store(data)) {
            return Ok(());
        }
        self.walk(addr.get(), data.len(), exec::Access::Write, Transfer::Probe)?;
        self.walk(addr.get(), data.len(), exec::Access::Write, Transfer::Store(data))?;
        self.remember(addr.get(), data.len(), true);
        Ok(())
    }

    /// 32 ビットの値を読む。
    ///
    /// # 契約
    /// - 拒む: `read` と同じ @test(accesses_are_whole_or_change_nothing)
    /// - 後: 4 バイトを小さい端から読んだ値 @test(accesses_are_whole_or_change_nothing)
    /// - 変える: self.backings, self.broken, self.fault, self.region
    /// - 失敗: 変えうる self.broken, self.fault — 理由か障害を覚える @test(accesses_are_whole_or_change_nothing)
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, Va) -> Result<u32, MemFault>)]
    pub fn read_u32(&mut self, addr: Va) -> Result<u32, MemFault> {
        let mut bytes = [0; 4];
        self.read(addr, &mut bytes)?;
        Ok(u32::from_le_bytes(bytes))
    }

    /// 32 ビットの値を書く。
    ///
    /// # 契約
    /// - 拒む: `write` と同じ @test(accesses_are_whole_or_change_nothing)
    /// - 後: 値を小さい端から 4 バイト書いた @test(accesses_are_whole_or_change_nothing)
    /// - 変える: self.backings, self.broken, self.fault, self.region
    /// - 失敗: 変えうる self.broken, self.fault — 理由か障害を覚える。内容は変えない @test(accesses_are_whole_or_change_nothing)
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, Va, u32) -> Result<(), MemFault>)]
    pub fn write_u32(&mut self, addr: Va, value: u32) -> Result<(), MemFault> {
        self.write(addr, &value.to_le_bytes())
    }

    /// 0 で終わるバイト列を、終わりの 0 を含めずに読む。`limit` バイト読んでも終わらなければ `None`。
    ///
    /// # 契約
    /// - 拒む: 終わりの 0 か `limit` バイトまでのどこかが読めなければ fault @test(accesses_are_whole_or_change_nothing)
    /// - 後: 終わりの 0 を含めないバイト列。`limit` バイト読んでも 0 が無ければ `None` @test(accesses_are_whole_or_change_nothing)
    /// - 変える: self.backings, self.broken, self.fault, self.region
    /// - 失敗: 変えうる self.broken, self.fault — 理由か障害を覚える @test(accesses_are_whole_or_change_nothing)
    /// - 順序: 一バイトずつ前から読む @test(accesses_are_whole_or_change_nothing)
    ///
    /// 篩型で絞らない: 上限はどの値でも (読み出すだけ — 返す長さは上限以下だが Vec の長さを Flux は結べない)
    #[flux_rs::spec(fn(&mut Self, Va, usize) -> Result<Option<Vec<u8>>, MemFault>)]
    pub fn read_c_string(&mut self, addr: Va, limit: usize) -> Result<Option<Vec<u8>>, MemFault> {
        let mut text = Vec::new();
        let mut at = addr;
        while text.len() < limit {
            let mut byte = [0];
            self.read(at, &mut byte)?;
            let [byte] = byte;
            if byte == 0 {
                return Ok(Some(text));
            }
            text.push(byte);
            at = at.wrapping_add(1);
        }
        Ok(None)
    }
}

impl Bus for Memory<'_> {
    /// # 契約
    /// - 拒む: `read` と同じ
    /// - 後: `read` と同じ
    /// - 変える: out, self.backings, self.broken, self.fault, self.region
    /// - 失敗: 変えうる self.broken, self.fault — `read` と同じ
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, u32, &mut [u8]) -> Result<(), MemFault>)]
    fn load(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        self.read(Va::new(addr), out)
    }

    /// # 契約
    /// - 拒む: 範囲のどこかが見えないか実行を許さなければ fault (`out` は書かない)
    /// - 後: `out` の長さだけ命令のバイトを読んだ
    /// - 変える: out, self.backings, self.broken, self.fault, self.region
    /// - 失敗: 変えうる self.broken, self.fault — 理由か障害を覚える。`out` は書かない
    /// - 順序: 全てを確かめてから読む
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, u32, &mut [u8]) -> Result<(), MemFault>)]
    fn fetch(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        self.fetch_code(addr, out)
    }

    /// # 契約
    /// - 拒む: `write` と同じ
    /// - 後: `write` と同じ
    /// - 変える: self.backings, self.broken, self.fault, self.region
    /// - 失敗: 変えうる self.broken, self.fault — `write` と同じ
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, u32, &[u8]) -> Result<(), MemFault>)]
    fn store(&mut self, addr: u32, data: &[u8]) -> Result<(), MemFault> {
        self.write(Va::new(addr), data)
    }
}

/// kome がこのプロセスを知らないときの頁の対応と保護 (どの世代とも違う値。次のアクセスが障害として止まる)。
const UNKNOWN_MAP: MapId = MapId::Space(u64::MAX);

impl sake_guestmem::backing::Backing for Memory<'_> {
    /// 対応と保護は、頁の全体が一つのマッピングの実体の区間なら、その実体・位置・権限 ([`MapId::Page`])、
    /// でなければ kome のアドレス空間の世代。内容の世代はその頁に見えている実体の頁の書き込みの数の和
    /// (どれかの書き込みで必ず増える)。kome がこのプロセスを知らないなら、どの世代とも違う値を返し、
    /// 次のアクセスが障害として止まる。
    ///
    /// # 契約
    /// - 後: 対応と保護の世代 (頁の全体が一つの実体の区間ならその実体・位置・権限、でなければアドレス空間の世代) と、頁に見えている実体の頁の書き込みの数の和。kome がこのプロセスを知らなければ、どの世代とも違う値 @test(a_page_generation_changes_exactly_when_its_bytes_or_protection_can_differ)
    fn generation(&self, page: Page) -> Generation {
        let unknown = Generation { map: UNKNOWN_MAP, contents: u64::MAX };
        let map = self.mapping(page);
        if map == UNKNOWN_MAP {
            return unknown;
        }
        let page = page.number();
        let mut contents = 0u64;
        let walked = self.pieces(page, |backing, offset, len| {
            contents = contents.saturating_add(self.backings.written(backing, offset, len));
        });
        if walked.is_err() {
            return unknown;
        }
        Generation { map, contents }
    }

    /// 頁の全体が一つのマッピングの実体の区間なら、その実体・位置・権限 ([`MapId::Page`])、でなければ kome の
    /// アドレス空間の世代。kome がこのプロセスを知らないなら、どの世代とも違う値。
    ///
    /// # 契約
    /// - 後: 頁の全体が一つの実体の区間ならその実体・位置・権限、でなければアドレス空間の世代。kome がこのプロセスを知らなければ、どの世代とも違う値 (`generation` の `map` と同じ) @test(a_page_generation_changes_exactly_when_its_bytes_or_protection_can_differ)
    fn mapping(&self, page: Page) -> MapId {
        let Ok(space) = self.kernel.map_generation(self.process) else { return UNKNOWN_MAP };
        self.page_mapping(page.number()).unwrap_or(MapId::Space(space.get()))
    }

    /// 印は、kome の実行インスタンスとこのプロセスのアドレス空間の世代 (頁の対応と保護を決める) と、書き込みの
    /// 数を変えた回数 (頁の内容の世代を決める)。kome がこのプロセスを知らなければ `None`。
    ///
    /// # 契約
    /// - 拒む: kome がこのプロセスを知らなければ `None`
    /// - 後: 実行インスタンス・アドレス空間の世代・書き込みの数を変えた回数 @test(a_page_generation_changes_exactly_when_its_bytes_or_protection_can_differ)
    fn stamp(&self) -> Option<Stamp> {
        let space = self.kernel.map_generation(self.process).ok()?;
        Some(Stamp { map: (self.kernel.instance().get(), space.get()), contents: self.backings.writes_changed })
    }

    /// 頁 `page` に見えている実体の頁を見張る。kome がこのプロセスを知らないなら何も見張らない
    /// (その頁の世代は [`Self::generation`] がどれとも違う値で返し、ブロックは入口で捨てられる)。
    ///
    /// # 契約
    /// - 後: 頁に見えている実体の頁を見張り、新しく見張った頁があれば見張りの世代を進める (kome がこのプロセスを知らなければ何もしない。そのとき印も `None` なので、統括はつなぎを残さない) @test(a_write_counts_exactly_when_it_reaches_a_watched_backing_page)
    /// - 変える: self.backings
    fn watch(&mut self, page: Page) {
        let page = page.number();
        // 見えている部分を一度別の列へ集めずに、見つけたその場で見張りに足す (ブロックの呼び出しごとに確保しない)。
        let Memory { kernel, process, backings, .. } = self;
        let Backings { watched, watch_epoch, .. } = &mut **backings;
        pieces_of(kernel, *process, page, |backing, offset, len| {
            let last = offset.saturating_add(len.saturating_sub(1)) >> PAGE_BITS;
            for at in (offset >> PAGE_BITS)..=last {
                if let Err(slot) = watched.binary_search(&(backing, at)) {
                    watched.insert(slot, (backing, at));
                    *watch_epoch = watch_epoch.saturating_add(1);
                }
            }
        })
        .ok();
    }

    /// # 契約
    /// - 後: 全ての見張りを外し、見張っていた頁があれば見張りの世代を進める @test(a_write_counts_exactly_when_it_reaches_a_watched_backing_page)
    /// - 変える: self.backings
    fn unwatch(&mut self) {
        if !self.backings.watched.is_empty() {
            self.backings.watched.clear();
            self.backings.watch_epoch = self.backings.watch_epoch.saturating_add(1);
        }
    }

    /// # 契約
    /// - 後: 見張りの世代 (見張った頁への書き込み・見張りの追加・外し・見張った実体の回収で進む) @test(a_write_counts_exactly_when_it_reaches_a_watched_backing_page)
    ///
    /// 篩型で絞らない: 個数はどの値でも (数えを返すだけ)
    #[flux_rs::spec(fn(&Self) -> u64)]
    fn watch_epoch(&self) -> u64 {
        self.backings.watch_epoch
    }

    /// # 契約
    /// - 拒む: ブロックに速い経路を開いていないか、このプロセスの速い経路の表が無ければ `None`
    /// - 後: 速い経路の表と、領域の先頭
    fn fast(&self) -> Option<sake_guestmem::backing::Fast<'_>> {
        let region = self.blocks?;
        let table = self.backings.tlbs.0.get(&self.process)?;
        Some(sake_guestmem::backing::Fast { table, region })
    }

    /// # 契約
    /// - 後: 表を (無ければ作って) 引き、そのアドレスの頁を載せられれば載せる (載せられなければ遅い経路のまま)
    /// - 変える: self.backings
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, u32, bool))]
    fn missed(&mut self, addr: u32, write: bool) {
        self.fill_table(u64::from(addr), if write { Access::Write } else { Access::Read });
    }

    /// # 契約
    /// - 拒む: 表を作れないか、頁を翻訳したコードの頁として守れなければ偽
    /// - 後: 頁の実体の頁を翻訳したコードの頁として守り、同じ実体を見せる他のプロセスの表でも書き込みの側を空けて真
    /// - 変える: self.backings
    /// - 順序: このプロセスで守ってから、他のプロセスの表の書き込みの側を空ける
    fn protect_code(&mut self, page: Page) -> bool {
        let Backings { tlbs, code, .. } = &mut *self.backings;
        if !tlbs.make(self.process) {
            return false;
        }
        let Some(tlb) = tlbs.table(self.process) else { return false };
        let Ok(protected) = tlb.protect_code(self.kernel, code, kome::GuestAddr::new(u64::from(page.start())), self.by) else { return false };
        // 同じ実体を見せている他のプロセスの表でも、書き込みの側を空ける。
        for (process, other) in &mut tlbs.0 {
            if *process != self.process {
                other.bar_writes(protected);
            }
        }
        true
    }

    /// # 契約
    /// - 後: 翻訳したコードの頁を全て忘れる。集まりは作り直さずに空にする (識別と変更の番号は続く) @test(a_table_left_behind_by_another_process_never_writes_to_code_after_a_full_discard)
    /// - 変える: self.backings
    fn release_code(&mut self) {
        self.backings.code.clear();
    }

    /// 実行の識別 (ホストが実行ごとに出す) とプロセス。
    ///
    /// # 契約
    /// - 後: 実行の識別と、プロセスの番号と世代を一つにした値
    fn space(&self) -> sake_guestmem::backing::Space {
        let process = (u64::from(self.process.slot()) << 32) | u64::from(self.process.generation());
        sake_guestmem::backing::Space(self.process.issuer().get(), process)
    }
}
