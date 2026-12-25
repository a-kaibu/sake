//! 翻訳したブロックとゲストのメモリの間の約束: 頁の世代 ([`Generation`])、メモリ全体の印 ([`Stamp`])、
//! メモリの識別 ([`Space`])、メモリが答える問い ([`Backing`])、速い経路の表 ([`FastTable`]・[`Fast`])。
//!
//! 統括 (sake-wasm の dispatch) はこの約束だけでメモリを見て、メモリ (sake の mem) はこの約束を実装する。

use sake_isa::Bus;

use crate::Page;

/// 頁の世代: 頁の対応か保護が変わると `map` が、内容が変わると `contents` が変わる。
/// どちらかが違えば、その頁の上で翻訳したブロックは捨てる。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Generation {
    /// 頁の対応と保護。
    pub map: MapId,
    /// 頁の内容の世代 (別名で見せた同じ内容への書き込みも数える)。
    pub contents: u64,
}

/// 頁の対応と保護の識別。頁に見えるバイト (どの実体のどこか) か頁の権限が変われば、前と違う値になる。
///
/// 頁の全体が一つの実体の一続きの区間に見えていれば、その区間と権限そのもの ([`MapId::Page`]) で、
/// 他の頁の対応の変更 (ヒープの確保・ファイルの対応づけ) では変わらない。アドレス空間の世代
/// ([`MapId::Space`]) で表すと、どこかの対応が変わるたびに全てのブロックを訳し直す
/// (docs/measurements.md「頁ごとの対応の識別」)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum MapId {
    /// 頁の全体が、実体 `backing` の `offset` バイト目から見え、権限が `prot` (読み・書き・実行の
    /// ビット)。
    Page {
        /// 実体の識別。
        backing: u64,
        /// 頁の先頭に対応する、実体の中の位置。
        offset: u64,
        /// 権限 (1: 読み、2: 書き、4: 実行)。
        prot: u8,
    },
    /// アドレス空間の対応と保護の世代 (どこかの対応か保護が変わるたびに進む)。頁が一つの区間に
    /// 見えていないときに使う。
    Space(u64),
}

impl Default for MapId {
    #[flux_rs::sig(fn() -> MapId)]
    fn default() -> MapId {
        MapId::Space(0)
    }
}

/// メモリ全体の印: 対応の世代と内容の書き込みの数。同じ印を返した二つの時点の間で、どの頁の
/// [`Generation`] も変わっていない (統括は印が同じならブロックの頁の世代を数え直さない)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    /// 対応の世代 (実行インスタンスと、アドレス空間の世代)。
    pub map: (u64, u64),
    /// 内容の世代: どこかの頁の書き込みの数が変わるたびに変わる。
    pub contents: u64,
}

/// メモリの識別。同じ 翻訳の統括 (sake-wasm の `Translator`) に渡しうる別のメモリ (別の実行・別のアドレス空間) とは違う値。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Space(pub u64, pub u64);

/// ゲストのメモリ。頁 ([`crate::PAGE`] バイト) ごとに世代を持つ。番地の型が `A`、頁の番号の型が `P` (既定は 32 ビットの CPU)。
pub trait Backing<A = u32, P = Page>: Bus<A> {
    /// 頁 `page` の世代。
    ///
    /// # 契約
    /// - 後: 頁 `page` の世代。その頁に見えている実体の頁の内容か、頁の対応・保護が変わるたびに違う値になる @test(a_host_write_between_runs_retranslates_the_block)
    #[flux_rs::sig(fn(&Self, page: P) -> Generation)]
    fn generation(&self, page: P) -> Generation;
    /// 頁 `page` の対応と保護 ([`Backing::generation`] の `map` と同じ値)。内容の世代を数えないので、頁の
    /// 世代より安い。統括は、見張りの世代 ([`Backing::watch_epoch`]) が同じ (見張った頁の内容が変わっていない)
    /// ときに、つないだブロックの頁が同じ実体の同じ所に見えているかだけをこれで確かめる。
    ///
    /// # 契約
    /// - 後: 頁 `page` の世代の `map` と同じ値 (頁の対応か保護が変わるたびに違う値になる) @test(a_page_generation_changes_exactly_when_its_bytes_or_protection_can_differ) @test(a_remapped_linked_block_between_runs_runs_the_new_code)
    #[flux_rs::sig(fn(&Self, page: P) -> MapId)]
    fn mapping(&self, page: P) -> MapId;
    /// このメモリの識別。
    ///
    /// # 契約
    /// - 後: このメモリの識別 (同じ統括に渡しうる別のメモリとは違う値) @test(another_memory_with_the_same_generations_is_translated_again)
    #[flux_rs::sig(fn(&Self) -> Space)]
    fn space(&self) -> Space;
    /// メモリ全体の印。分からなければ `None` (統括はいつも頁の世代を数え直す)。
    ///
    /// # 契約
    /// - 拒む: 印を持たないメモリは `None`
    /// - 後: 同じ印を返した二つの時点の間で、どの頁の世代も同じ @test(a_page_generation_changes_exactly_when_its_bytes_or_protection_can_differ)
    #[flux_rs::sig(fn(&Self) -> Option<Stamp>)]
    fn stamp(&self) -> Option<Stamp>;
    /// 頁 `page` に見えている実体の頁を見張る。以後、その実体の頁への書き込みは (どの別名の
    /// アドレスからでも) [`Backing::watch_epoch`] を進める。まだ見張っていなかった頁を見張ったときも進める。
    ///
    /// # 契約
    /// - 後: 頁 `page` に見えている実体の頁を見張る。以後、その実体の頁へのどの別名からの書き込みも watch_epoch を進める。新しく見張った頁があれば watch_epoch を進める @test(a_chained_store_through_an_alias_unlinks_the_block_it_rewrites) @test(a_write_counts_exactly_when_it_reaches_a_watched_backing_page)
    /// - 変える: self
    #[flux_rs::sig(fn(&mut Self, page: P))]
    fn watch(&mut self, page: P);
    /// 見張りを全て外す。見張っていた頁があれば [`Backing::watch_epoch`] を進める。
    ///
    /// # 契約
    /// - 後: 見張りを全て外す。見張っていた頁があれば watch_epoch を進める @test(a_chained_store_through_an_alias_unlinks_the_block_it_rewrites) @test(a_write_counts_exactly_when_it_reaches_a_watched_backing_page)
    /// - 変える: self
    #[flux_rs::sig(fn(&mut Self))]
    fn unwatch(&mut self);
    /// 見張りの世代: 見張った実体の頁への書き込み・見張りの追加・見張りを外すこと・見張った実体の回収のたびに進む
    /// (減らない)。二つの時点で同じ値なら、その間に見張った頁の内容は変わらず、見張りの集まりも同じ。
    /// 統括は、実行の終わりと次の実行の始まりでこの値が同じなら、実行をまたいでつなぎを残す。
    ///
    /// # 契約
    /// - 後: 見張りの世代 (見張った頁への書き込み・見張りの追加・外し・見張った実体の回収で進み、減らない) @test(a_chained_store_through_an_alias_unlinks_the_block_it_rewrites) @test(a_write_counts_exactly_when_it_reaches_a_watched_backing_page)
    ///
    /// 篩型で絞らない: 世代は進んだかだけを比べ、値そのものに意味は無い
    #[flux_rs::sig(fn(&Self) -> u64)]
    fn watch_epoch(&self) -> u64;
    /// 速い経路の表と領域。無ければ `None` (ブロックの全てのアクセスは遅い経路を通る)。
    ///
    /// # 契約
    /// - 拒む: 速い経路の表が無ければ `None` (ブロックの全てのアクセスは遅い経路を通る)
    /// - 後: 速い経路の表と領域の先頭 @test(a_loop_over_data_takes_the_fast_path)
    #[flux_rs::sig(fn(&Self) -> Option<Fast>)]
    fn fast(&self) -> Option<Fast<'_>>;
    /// ブロックが速い経路で外れて遅い経路で答えたアクセスの頁を、載せられれば表に載せる (次からは
    /// 速い経路で当たる)。載せられない頁 (翻訳したコードの頁への書き込みなど) は載せない。
    ///
    /// # 契約
    /// - 後: 速い経路で外れて遅い経路で答えた `addr` の頁を、載せられれば表に載せる (翻訳したコードの頁への書き込みは載せない)。答えは [`Filled`] @test(byte_and_word_accesses_take_the_fast_path_except_across_pages)
    /// - 変える: self
    ///
    /// 篩型で絞らない: どの 32 ビットの番地も外れうる
    #[flux_rs::sig(fn(&mut Self, addr: A, write: bool) -> Filled)]
    fn missed(&mut self, addr: A, write: bool) -> Filled;
    /// 頁 `page` に見えている実体の頁を、翻訳したコードの頁にする。以後その実体の頁への書き込みは
    /// (どの別名・どのプロセスからでも) 速い経路を通らない。できなければ `false` (その頁の上の
    /// ブロックは置かない)。翻訳した直後、ブロックを置く前に呼ぶ。
    ///
    /// # 契約
    /// - 後: 頁 `page` に見えている実体の頁を翻訳したコードの頁にして `true` (以後その実体の頁への書き込みは速い経路を通らない)。できなければ `false` @test(a_write_to_code_read_through_the_table_takes_the_slow_path)
    /// - 変える: self
    #[flux_rs::sig(fn(&mut Self, page: P) -> bool)]
    fn protect_code(&mut self, page: P) -> bool;
    /// 翻訳したコードの頁を全て外す (置き場を空にした後)。
    ///
    /// # 契約
    /// - 後: 翻訳したコードの頁を全て外す @test(a_full_cache_is_emptied_and_a_block_larger_than_the_cache_is_interpreted)
    /// - 変える: self
    #[flux_rs::sig(fn(&mut Self))]
    fn release_code(&mut self);
}

/// [`Backing::missed`] が表のどこを変えたか。表の写しを持つ実行器は、変わった所だけを写し直す。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filled {
    /// この番号の項目のほかは何も変えていない (この項目も変えていないことがある)。
    Only(u32),
    /// どの項目も変わったかもしれない (表を今のアドレス空間に合わせ直した、表が無い)。
    Any,
}

/// 速い経路の表 ([`crate::tlb::TLB_SLOTS`] 項目、一項目は読み出しの頁・書き込みの頁・位置の差の三語)。
pub trait FastTable {
    /// 項目の数。
    ///
    /// # 契約
    /// - 後: 表の項目の数 @test(a_loop_over_data_takes_the_fast_path)
    #[flux_rs::sig(fn(&Self) -> u32{v: v <= 4096})]
    fn slots(&self) -> u32;
    /// 最初の項目の、ホスト (sake) のメモリの中の番地。表はこの番地から動かない。
    ///
    /// # 契約
    /// - 後: 最初の項目のホストのメモリの中の番地 (表はこの番地から動かない) @test(a_loop_over_data_takes_the_fast_path)
    ///
    /// 篩型で絞らない: ホストのメモリの番地で、どの値もありうる
    #[flux_rs::sig(fn(&Self) -> usize)]
    fn host_addr(&self) -> usize;
    /// 全ての項目を `out` へ書く (一語 4 バイト、小さい方から)。長さが合わなければ `false`。
    ///
    /// # 契約
    /// - 後: 長さが表と同じなら全ての項目を `out` へ書いて `true` (一語 4 バイト、リトルエンディアン)。合わなければ何も書かずに `false` @test(a_loop_over_data_takes_the_fast_path)
    /// - 変える: out
    #[flux_rs::sig(fn(&Self, out: &mut [u8]) -> bool)]
    fn copy_to(&self, out: &mut [u8]) -> bool;
    /// 番号 `slot` の項目だけを `out` へ書く ([`FastTable::copy_to`] の、その項目の部分)。無い項目なら `false`。
    ///
    /// # 契約
    /// - 後: `slot` の項目があって `out` が一つの項目の長さなら、[`FastTable::copy_to`] がその項目に書くバイトを `out` へ書いて `true`。他は何も書かずに `false` @test(a_table_copied_entry_by_entry_equals_the_whole_copy)
    /// - 変える: out
    ///
    /// 篩型で絞らない: 番号はどの値でも (無い項目は `false`)
    #[flux_rs::sig(fn(&Self, slot: u32, out: &mut [u8]) -> bool)]
    fn copy_entry(&self, slot: u32, out: &mut [u8]) -> bool;
    /// 変更の番号。項目が変わりうるたびに違う値になる (同じ値なら、前に [`FastTable::copy_to`] で写した
    /// 内容が今も同じ)。実行器は写しを持つとき、番号が同じなら写し直さない。
    ///
    /// # 契約
    /// - 後: 項目が変わりうる操作のたびに違う値 (同じ値の間は項目が変わらない) @test(a_loop_over_data_takes_the_fast_path)
    ///
    /// 篩型で絞らない: 番号は違うかだけを比べ、値そのものに意味は無い
    #[flux_rs::sig(fn(&Self) -> u64)]
    fn epoch(&self) -> u64;
}

/// 速い経路: 表と、領域の先頭の `env.guest` の中の番地 ([`crate::region::BlockRegion::base`])。
#[derive(Clone, Copy)]
pub struct Fast<'a> {
    /// 表。
    pub table: &'a dyn FastTable,
    /// 領域の先頭の番地。
    pub region: u32,
}
