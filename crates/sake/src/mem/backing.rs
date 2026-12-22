//! 翻訳したブロックから見たメモリ ([`Backing`]): 頁の世代、見張り、速い経路の表。番地の幅は頁の型が決める。

use kome::Access;
use sake_guestmem::backing::{Backing, Fast, Filled, Generation, MapId, Space, Stamp};
use sake_guestmem::{PAGE_BITS, Page, PageOf, WidePage};
use sake_isa::{Addr64, Bus};

use super::pieces::pieces_of;
use super::table::Word;
use super::{Backings, Memory};

/// kome がこのプロセスを知らないときの頁の対応と保護 (どの世代とも違う値。次のアクセスが障害として止まる)。
const UNKNOWN_MAP: MapId = MapId::Space(u64::MAX);

/// 番地の幅ごとの、頁と番地の 64 ビットの値。
pub(super) trait Located<A>: PageOf<A> {
    /// 速い経路の表の項目の語。
    type Word: Word;
    /// 頁の先頭の番地。
    ///
    /// # 契約
    /// - 後: 同じ値の番地
    ///
    /// 篩型で絞らない: 番地はどの値でも
    #[flux_rs::spec(fn(Self) -> u64)]
    fn first(self) -> u64;
    /// 番地 `addr`。
    ///
    /// # 契約
    /// - 後: 同じ値の番地
    ///
    /// 篩型で絞らない: 番地はどの値でも
    #[flux_rs::spec(fn(A) -> u64)]
    fn long(addr: A) -> u64;
}

impl Located<u32> for Page {
    type Word = u32;

    ///
    /// 篩型で絞らない: 番地はどの値でも (幅を広げるだけ)
    #[flux_rs::spec(fn(Self) -> u64)]
    fn first(self) -> u64 {
        u64::from(self.start())
    }

    ///
    /// 篩型で絞らない: 番地はどの値でも (幅を広げるだけ)
    #[flux_rs::spec(fn(u32) -> u64)]
    fn long(addr: u32) -> u64 {
        u64::from(addr)
    }
}

impl Located<Addr64> for WidePage {
    type Word = u64;

    ///
    /// 篩型で絞らない: 番地はどの値でも (値を取り出すだけ)
    #[flux_rs::spec(fn(Self) -> u64)]
    fn first(self) -> u64 {
        self.start().get()
    }

    ///
    /// 篩型で絞らない: 番地はどの値でも (値を取り出すだけ)
    #[flux_rs::spec(fn(Addr64) -> u64)]
    fn long(addr: Addr64) -> u64 {
        addr.get()
    }
}

impl<'a, A, P: Located<A>> Backing<A, P> for Memory<'a>
where
    Memory<'a>: Bus<A>,
{
    /// 対応と保護は、頁の全体が一つのマッピングの実体の区間なら、その実体・位置・権限 ([`MapId::Page`])、
    /// でなければ kome のアドレス空間の世代。内容の世代はその頁に見えている実体の頁の書き込みの数の和
    /// (どれかの書き込みで必ず増える)。kome がこのプロセスを知らないなら、どの世代とも違う値を返し、
    /// 次のアクセスが障害として止まる。
    ///
    /// # 契約
    /// - 後: 対応と保護の世代 (頁の全体が一つの実体の区間ならその実体・位置・権限、でなければアドレス空間の世代) と、頁に見えている実体の頁の書き込みの数の和。kome がこのプロセスを知らなければ、どの世代とも違う値 @test(a_page_generation_changes_exactly_when_its_bytes_or_protection_can_differ)
    fn generation(&self, page: P) -> Generation {
        let unknown = Generation { map: UNKNOWN_MAP, contents: u64::MAX };
        let map = self.mapping(page);
        if map == UNKNOWN_MAP {
            return unknown;
        }
        let mut contents = 0u64;
        let walked = self.pieces(page.first(), |backing, offset, len| {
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
    fn mapping(&self, page: P) -> MapId {
        let Ok(space) = self.kernel.map_generation(self.process) else { return UNKNOWN_MAP };
        self.page_mapping(page.first()).unwrap_or(MapId::Space(space.get()))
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
    fn watch(&mut self, page: P) {
        // 見えている部分を一度別の列へ集めずに、見つけたその場で見張りに足す (ブロックの呼び出しごとに確保しない)。
        let Memory { kernel, process, backings, .. } = self;
        let Backings { watched, watch_epoch, .. } = &mut **backings;
        pieces_of(kernel, *process, page.first(), |backing, offset, len| {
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
    fn fast(&self) -> Option<Fast<'_>> {
        let region = self.blocks?;
        let table = P::Word::table(&self.backings.tlbs, self.process)?;
        Some(Fast { table, region })
    }

    /// # 契約
    /// - 後: 表を (無ければ作って) 引き、そのアドレスの頁を載せられれば載せる (載せられなければ遅い経路のまま)。答えは Table::fill と同じ
    /// - 変える: self.backings
    ///
    /// 篩型で絞らない: 番地はどの値でも (載せられなければ遅い経路のまま)
    #[flux_rs::spec(fn(&mut Self, A, bool) -> Filled)]
    fn missed(&mut self, addr: A, write: bool) -> Filled {
        self.fill_table::<P::Word>(P::long(addr), if write { Access::Write } else { Access::Read })
    }

    /// # 契約
    /// - 拒む: 表を作れないか、頁を翻訳したコードの頁として守れなければ偽
    /// - 後: 頁の実体の頁を翻訳したコードの頁として守り、同じ実体を見せる他のプロセスの表でも書き込みの側を空けて真。既に守っている頁なら何も変えずに真 (どの表も、守ってからは書き込みの側を載せず、合わせるときに空けている) @test(sake::codeset codeset::a_page_already_holding_code_is_protected_again_without_touching_the_table)
    /// - 変える: self.backings
    /// - 順序: このプロセスで守ってから、他のプロセスの表の書き込みの側を空ける
    fn protect_code(&mut self, page: P) -> bool {
        let Backings { tlbs, code, .. } = &mut *self.backings;
        let addr = kome::GuestAddr::new(page.first());
        // 同じ頁のブロックを訳すたびに、表の全ての項目を調べ直さない。
        if let Some(byte) = kome::GuestRange::new(addr, 1)
            && let Ok(Ok(span)) = self.kernel.translate(self.process, byte, Access::Execute)
            && code.holds(code.page_of(span.backing(), span.offset()))
        {
            return true;
        }
        if !tlbs.make::<P::Word>(self.process) {
            return false;
        }
        let Some(tlb) = P::Word::table_mut(tlbs, self.process) else { return false };
        let Ok(protected) = tlb.protect_code(self.kernel, code, addr, self.by) else { return false };
        // 同じ実体を見せている他のプロセスの表でも、書き込みの側を空ける。
        tlbs.bar_others(self.process, protected);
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
    fn space(&self) -> Space {
        let process = (u64::from(self.process.slot()) << 32) | u64::from(self.process.generation());
        Space(self.process.issuer().get(), process)
    }
}
