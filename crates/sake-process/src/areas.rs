//! 利用者の番地の、どこからどこまでが何に使われているかの表 (Linux の VMA、XNU の VM マップの項目)。
//!
//! 番地の数だけの純粋な計算で、内容を置いたか ([`crate::space`]) は知らない。

use std::ops::Range;
use kome::Prot;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 範囲の出どころ。並んだ範囲を一つにまとめてよいかと、下へ伸びるかを決める。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// 自分だけの 0 のページ。
    Private,
    /// 量を数えないと約束して置いた、自分だけの 0 のページ (Linux の MAP_NORESERVE)。
    Unreserved,
    /// 下へ伸びるスタック。
    Stack,
    /// 一度に置いたもの (実行ファイルの区画)。番号の同じ所だけが続きになる。
    Object(u32),
    /// 写したプロセス (fork) と同じ内容を分け合う所。分け合うものの同じ所だけが続きになる。
    Shared(SharedObject),
    /// 使われているが、触れても内容の無い所 (終わりより先に対応づけたファイルのページ)。番号の同じ所だけが続きになる。
    Absent(u32),
    /// 触れたときに OS の層が内容を置く所 (共有するファイルのページ)。番号の同じ所だけが続きになる。
    Shown(u32),
}

/// 分け合うもの一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum SharedObject {
    /// 無名の対応づけ。作ったアドレス空間の通し番号と、その空間の中の番号で、他のものと区別する。
    Anonymous {
        /// 作ったアドレス空間の通し番号。
        maker: u32,
        /// その空間の中の番号。
        number: u32,
    },
    /// System V の共有メモリの対応づけ。
    Segment(Attachment),
    /// 利用者とカーネルが分け合う輪の対応づけ。
    Queue(Queued),
}

/// 輪の一つの部分を対応づけたもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Queued {
    /// 輪の番号。
    pub number: u64,
    /// 輪の中の部分。
    pub part: u8,
    /// 部分の先頭を置いた番地。
    pub base: u64,
}

/// System V の共有メモリを一度対応づけたもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Attachment {
    /// 組の番号。
    pub segment: u32,
    /// 組を作った時の鍵。
    pub key: u32,
    /// 組の先頭を置いた番地。
    pub base: u64,
    /// 書けるように対応づけた。
    pub writable: bool,
}

/// 使われている範囲 (終わりは含まない)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Area {
    /// 先頭の番地。
    pub start: u64,
    /// 終わりの番地 (含まない)。
    pub end: u64,
    /// 権限。
    pub prot: Prot,
    /// 出どころ。
    pub kind: Kind,
}

impl Area {
    /// この範囲が、すぐ下の `below` と一つの範囲か。
    fn continues(&self, below: &Area) -> bool {
        // (System V の共有メモリは、分けた範囲を Linux がまとめ直さない)
        let joins = !matches!(self.kind, Kind::Shared(SharedObject::Segment(_) | SharedObject::Queue(_)));
        joins && below.end == self.start && below.prot == self.prot && below.kind == self.kind
    }

    /// 空きを探すときに塞ぐ範囲の先頭。スタックは下に `gap` だけ空ける。
    ///
    /// # 契約
    /// - 後: スタックなら `gap` だけ下、他は先頭 @test(sake-process areas::tests::gaps_match_an_exhaustive_search)
    #[must_use]
    pub const fn guarded_start(&self, gap: u64) -> u64 {
        match self.kind {
            Kind::Stack => self.start.saturating_sub(gap),
            Kind::Private | Kind::Unreserved | Kind::Object(_) | Kind::Shared(_) | Kind::Absent(_) | Kind::Shown(_) => self.start,
        }
    }
}

/// 使われている範囲の表。番地の昇順で、重ならず、続きの範囲は一つにまとまっている。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Areas {
    list: Vec<Area>,
}

impl Areas {
    /// 全ての範囲 (番地の昇順)。
    ///
    /// # 契約
    /// - 後: 全ての範囲 @test(sake-process areas::tests::the_table_follows_a_page_map)
    #[must_use]
    pub const fn as_slice(&self) -> &[Area] {
        self.list.as_slice()
    }

    /// 範囲の数。
    ///
    /// # 契約
    /// - 後: 範囲の数 @test(sake-process areas::tests::the_table_follows_a_page_map)
    #[must_use]
    pub const fn count(&self) -> usize {
        self.list.len()
    }

    /// `at` より上で終わる最初の範囲の位置。
    fn position(&self, at: u64) -> usize {
        self.list.partition_point(|area| area.end <= at)
    }

    /// `at` を含むか、その上の最初の範囲。
    ///
    /// # 契約
    /// - 拒む: そのような範囲が無ければ `None`
    /// - 後: 終わりが `at` より大きい最初の範囲 @test(sake-process areas::tests::the_table_follows_a_page_map)
    #[must_use]
    pub fn at_or_above(&self, at: u64) -> Option<Area> {
        self.list.get(self.position(at)).copied()
    }

    /// `at` 以下で終わる最後の範囲。
    ///
    /// # 契約
    /// - 拒む: そのような範囲が無ければ `None`
    /// - 後: 終わりが `at` 以下の最後の範囲 @test(sake-process areas::tests::the_table_follows_a_page_map)
    #[must_use]
    pub fn below(&self, at: u64) -> Option<Area> {
        self.position(at).checked_sub(1).and_then(|last| self.list.get(last)).copied()
    }

    /// `start` から `end` までに、使われている所があるか。
    ///
    /// # 契約
    /// - 後: どれかの範囲と重なれば真 @test(sake-process areas::tests::the_table_follows_a_page_map)
    #[must_use]
    pub fn overlaps(&self, range: &Range<u64>) -> bool {
        self.at_or_above(range.start).is_some_and(|area| area.start < range.end)
    }

    /// `range` を空ける。
    ///
    /// # 契約
    /// - 後: 範囲の中は空きで、外は変わらない @test(sake-process areas::tests::the_table_follows_a_page_map)
    #[flux_rs::spec(fn(&mut Self, &Range<u64>))]
    pub fn remove(&mut self, range: &Range<u64>) {
        self.rewrite(range, |_| None);
    }

    /// 空いている範囲 `area` を足す。
    ///
    /// # 契約
    /// - 前: `area` は空でなく、どの範囲とも重ならない @caller
    /// - 後: `area` を足し、上下の続きの範囲とまとめた @test(sake-process areas::tests::the_table_follows_a_page_map)
    pub fn insert(&mut self, area: Area) {
        let at = self.position(area.start);
        self.list.insert(at, area);
        self.join(at, at);
    }

    /// `range` の使われている所を、権限 `prot` にする。先頭から途切れずに変えた範囲の終わりを返す。
    ///
    /// # 契約
    /// - 後: `range` の先頭から最初の空きか終わりまでの権限が `prot` で、他は変わらない。返す値はその終わり @test(sake-process areas::tests::the_table_follows_a_page_map)
    #[flux_rs::spec(fn(&mut Self, &Range<u64>, Prot) -> u64)]
    pub fn protect(&mut self, range: &Range<u64>, prot: Prot) -> u64 {
        let mut covered = range.start;
        for area in self.list.iter().skip(self.position(range.start)) {
            if area.start > covered || covered >= range.end {
                break;
            }
            covered = area.end.min(range.end);
        }
        self.rewrite(&(range.start..covered), |part| Some(Area { prot, ..part }));
        covered
    }

    /// 先頭が `added` の終わりにある範囲を、`added` の始まりまで下に広げる。
    ///
    /// # 契約
    /// - 前: `added` は空いている @caller
    /// - 後: その範囲の先頭は `added` の始まり。下の続きの範囲とまとめた @test(sake-process areas::tests::the_table_follows_a_page_map)
    #[flux_rs::spec(fn(&mut Self, &Range<u64>))]
    pub fn extend_down(&mut self, added: &Range<u64>) {
        let at = self.position(added.end);
        if let Some(area) = self.list.get_mut(at).filter(|area| area.start == added.end) {
            area.start = added.start;
            self.join(at, at);
        }
    }

    /// `range` にかかる範囲を端で切り、中の部分を `change` の答えに置き換える。
    #[flux_rs::spec(fn<F>(&mut Self, &Range<u64>, F))]
    fn rewrite<F: Fn(Area) -> Option<Area>>(&mut self, range: &Range<u64>, change: F) {
        if range.is_empty() {
            return;
        }
        let (start, end) = (range.start, range.end);
        let first = self.position(start);
        let touched = self.list.iter().skip(first).take_while(|area| area.start < end).count();
        let mut parts = Vec::with_capacity(touched.saturating_add(2));
        for area in self.list.iter().skip(first).take(touched) {
            let below = Area { end: area.end.min(start), ..*area };
            let inside = Area { start: area.start.max(start), end: area.end.min(end), ..*area };
            let above = Area { start: area.start.max(end), ..*area };
            let changed = change(inside);
            // (何も変えない所は、分けない)
            if changed == Some(inside) {
                parts.push(*area);
                continue;
            }
            if below.start < below.end {
                parts.push(below);
            }
            if let Some(changed) = changed {
                parts.push(changed);
            }
            if above.start < above.end {
                parts.push(above);
            }
        }
        let count = parts.len();
        self.list.splice(first..first.saturating_add(touched), parts);
        self.join(first, first.saturating_add(count));
    }

    /// `first` から `last` までの位置の範囲を、すぐ下の続きの範囲とまとめる (`last` の一つ上も見る)。
    #[flux_rs::spec(fn(&mut Self, usize, usize))]
    fn join(&mut self, first: usize, last: usize) {
        for at in (first..=last.saturating_add(1)).rev() {
            let Some(before) = at.checked_sub(1) else { continue };
            let Some(area) = self.list.get(at).copied() else { continue };
            if let Some(below) = self.list.get_mut(before).filter(|below| area.continues(below)) {
                below.end = area.end;
                self.list.remove(at);
            }
        }
    }
}

/// 探す空き。
#[derive(Clone, Copy, Debug)]
pub struct Wanted {
    /// 要る長さ。
    pub len: u64,
    /// スタックの下に空けておく長さ。
    pub gap: u64,
}

/// 番地の昇順で重ならない `areas` の間で、`within` の、`wanted.len` バイトが入る最も高い空きの、上の端に寄せた先頭。空きのすぐ上が
/// スタックなら、その下の `wanted.gap` は塞がっている。
///
/// # 契約
/// - 前: `areas` は番地の昇順で、重ならない @caller
/// - 拒む: 入る空きが無ければ `None`
/// - 後: 範囲の中で、どの使われている範囲とも、すぐ上のスタックの隙間とも重ならない最も高い先頭 @test(sake-process areas::tests::gaps_match_an_exhaustive_search) @test(sake-process areas::tests::only_the_nearest_area_above_keeps_its_gap) @kani(linux_highest_gap)
#[must_use]
pub fn highest_gap(areas: &[Area], within: &Range<u64>, Wanted { len, gap }: Wanted) -> Option<u64> {
    let (low, high) = (within.start, within.end);
    let mut ceiling = high;
    for area in areas.iter().rev() {
        if let Some(start) = ceiling.checked_sub(len).filter(|start| *start >= area.end.max(low)) {
            return Some(start);
        }
        // Linux が見る隙間は、空きのすぐ上の範囲のものだけ。その上のスタックの隙間が届いていても塞がない。
        ceiling = high.min(area.guarded_start(gap));
    }
    ceiling.checked_sub(len).filter(|start| *start >= low)
}

/// 番地の昇順で重ならない `areas` の間で、`within` の、`wanted.len` バイトが入る最も低い空きの先頭。空きのすぐ上がスタックなら、
/// その下の `wanted.gap` は塞がっている。
///
/// # 契約
/// - 前: `areas` は番地の昇順で、重ならない @caller
/// - 拒む: 入る空きが無ければ `None`
/// - 後: 範囲の中で、どの使われている範囲とも、すぐ上のスタックの隙間とも重ならない最も低い先頭 @test(sake-process areas::tests::gaps_match_an_exhaustive_search) @test(sake-process areas::tests::only_the_nearest_area_above_keeps_its_gap)
#[must_use]
pub fn lowest_gap(areas: &[Area], within: &Range<u64>, Wanted { len, gap }: Wanted) -> Option<u64> {
    let (low, high) = (within.start, within.end);
    let mut floor = low;
    for area in areas {
        if floor.checked_add(len).is_some_and(|end| end <= area.guarded_start(gap).min(high)) {
            return Some(floor);
        }
        floor = floor.max(area.end);
    }
    floor.checked_add(len).filter(|end| *end <= high).map(|_| floor)
}
