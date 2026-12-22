//! メモリの管理のシステムコール (mmap・munmap・mprotect・brk) と、スタックの伸び。
//!
//! 置き場所は、番地の無作為化を切った Linux (`setarch -R`) と同じ決め方をする: 新しいマッピングは [`Abi::mmap_base`] から下へ、
//! 入る最も高い空きに置き、無ければ [`Abi::bottom_up_base`] から上へ探す。

use kome::{Access, Prot, Resource};
use sake::guest::len64;
use sake_guestmem::region::Region;
use sake_cpu::alu::low32;
use sake_process::abort::Abort;
use sake_process::areas::{Area, Areas, Kind, highest_gap, lowest_gap};
use sake_process::space::{PAGE_BYTES, Space, is_accessible, page_down, page_up, within_page};

use crate::abi::Abi;
use crate::elf::{Image, Malformed, Segment, StackMark};
use crate::end::{Case, End, Signal, state};
use crate::errno::Errno;
use crate::stack::Stack;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 上から下へ探すときの、最も低い番地。
const SEARCH_LOWEST: u64 = PAGE_BYTES;
/// 伸びるスタックの下に空ける幅 (256 ページ)。
const GUARD_GAP: u64 = 256 * PAGE_BYTES;
/// スタックの大きさの上限 (RLIMIT_STACK)。
const STACK_LIMIT: u64 = 8 * 1024 * 1024;
/// 最初のスタックに、文字列のページの下へ足す幅。
const STACK_EXTRA: u64 = 128 * 1024;

/// 使われている範囲の数の上限の既定 (vm.max_map_count)。
const AREA_LIMIT: usize = 65_530;
/// 触れた番地の周りに、一度に内容を置く幅 (番地の並びの区切り)。
const WINDOW: u64 = 64 * PAGE_BYTES;

/// この機械のメモリの量 (16 GiB。スワップは無い)。Linux は既定 (vm.overcommit_memory = 0) で、一度に書けるようにするページがこれを
/// 超えるときだけ断る。
const MACHINE_MEMORY: u64 = 1 << 34;

/// システムコールの答えのうち、これより大きいものは errno の符号を変えたもの。
const ERRORS: u64 = u64::MAX - 4095;

/// mmap・mprotect の権限の旗。
const PROT_READ: u32 = 1;
const PROT_WRITE: u32 = 2;
const PROT_EXEC: u32 = 4;
/// 原子的な操作に使う印 (x86 でも Arm64 でも意味が無い)。
const PROT_SEM: u32 = 8;
const PROT_GROWSDOWN: u32 = 0x0100_0000;
const PROT_GROWSUP: u32 = 0x0200_0000;

/// mmap の種類 (下の 4 ビット)。
const MAP_TYPE: u32 = 0xF;
const MAP_SHARED: u32 = 1;
const MAP_PRIVATE: u32 = 2;
const MAP_SHARED_VALIDATE: u32 = 3;
const MAP_FIXED: u32 = 0x10;
const MAP_ANONYMOUS: u32 = 0x20;
const MAP_GROWSDOWN: u32 = 0x100;
const MAP_LOCKED: u32 = 0x2000;
const MAP_NORESERVE: u32 = 0x4000;
const MAP_HUGETLB: u32 = 0x4_0000;
const MAP_FIXED_NOREPLACE: u32 = 0x10_0000;

/// 対応づけを頼まれた記述子の指すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    /// 読める端 (標準入力)。
    Read,
    /// 書ける端 (標準出力と標準エラー)。
    Write,
    /// 中身のあるファイルかディレクトリか、ゲストの作ったパイプ。
    File,
}

/// ゲストへ返る失敗か、実行を止める理由。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// ゲストへ返る。
    Errno(Errno),
    /// 扱わない使い方。
    Unsupported(Case),
    /// 実行を止める。
    End(End),
    /// システムコールの送ったシグナルで終わる。
    Killed(Signal),
}

impl From<Errno> for Failure {
    fn from(error: Errno) -> Failure {
        Failure::Errno(error)
    }
}

impl From<Abort> for Failure {
    fn from(abort: Abort) -> Failure {
        Failure::End(End::from(abort))
    }
}

impl From<End> for Failure {
    fn from(end: End) -> Failure {
        Failure::End(end)
    }
}

/// Linux の一つのプロセスのメモリ。
pub struct ProcessMemory<R> {
    /// 番地の範囲の決まり。
    abi: Abi,
    /// 内容を置いてある所。使われていても、触れるまでは内容を置かない。
    pub(crate) space: Space<R>,
    /// 使われている所。
    areas: Areas,
    /// 次に置くものの番号 ([`Kind::Object`])。
    objects: u32,
    /// 使われている範囲の数の上限 (vm.max_map_count)。
    area_limit: usize,
    /// 置ける最も低い番地。
    lowest: u64,
    /// 望む番地が低すぎるときに上げる先で、スタックが伸びられる最も低い番地。設定がカーネルの組み込みの値 ([`Abi::lowest`]) より低くても、
    /// 組み込みの値までは下がらない。
    raised: u64,
    /// brk の初めの値と今の値。
    break_start: u64,
    break_now: u64,
    /// 読めるページを全て実行できるようにする (READ_IMPLIES_EXEC。スタックの印の無い実行ファイル)。
    read_executes: bool,
}

/// 権限の旗 `bits` の権限。どちらの CPU のページも、書けるか実行できれば読める (Arm64 では、実行だけを許す FEAT_EPAN が CPU に無い)。
///
/// # 契約
/// - 後: 読み・書き・実行の旗の権限。書けるか実行できれば読める @kani(linux_page_protection)
///
/// 篩型で絞らない: 旗はどのビットの組でも (他のビットは見ない)
#[flux_rs::spec(fn(u32) -> Prot)]
const fn protection(bits: u32) -> Prot {
    let (write, execute) = (bits & PROT_WRITE != 0, bits & PROT_EXEC != 0);
    let read = bits & PROT_READ != 0 || write || execute;
    Prot::NONE.with_if(Access::Read, read).with_if(Access::Write, write).with_if(Access::Execute, execute)
}

/// `start` から `unit` だけ余分に空いている所の、`unit` の倍数の最も高い番地。
///
/// # 契約
/// - 前: `unit` は 0 でなく、`start` に `unit` を足しても溢れない @caller
/// - 後: `start` より上、`unit` 以内で、`unit` の倍数 @kani(linux_huge_page_boundary)
///
/// 篩型で絞らない: 番地はどの値でも (引くだけ)
#[flux_rs::spec(fn(u64, u64) -> u64)]
const fn highest_aligned(start: u64, unit: u64) -> u64 {
    let end = start.saturating_add(unit);
    match end.checked_rem(unit) {
        Some(over) => end.saturating_sub(over),
        None => end,
    }
}

impl<R: Region> ProcessMemory<R> {
    /// `abi` のプロセスの空のアドレス空間 `space` に、イメージ `image` の区画を置く。`lowest` は置ける最も低い番地。
    ///
    /// # 契約
    /// - 拒む: 区画が重なるか kome の失敗と資源の上限なら `End`
    /// - 後: 区画の内容と続く 0 のページがあり、brk はイメージの終わりをページへ切り上げた所から始まる @test(sort_orders_like_linux)
    ///
    /// 篩型で絞らない: 番地はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(Abi, Space<R>, Image, u64) -> Result<ProcessMemory<R>, End>)]
    pub(crate) fn new(abi: Abi, space: Space<R>, image: Image, lowest: u64) -> Result<ProcessMemory<R>, End> {
        let start = page_up(image.end);
        let mut memory = ProcessMemory {
            abi,
            space,
            areas: Areas::default(),
            objects: 0,
            area_limit: AREA_LIMIT,
            lowest,
            raised: lowest.max(abi.lowest()),
            break_start: start,
            break_now: start,
            read_executes: read_executes(abi, image.stack),
        };
        for segment in image.segments {
            memory.place_segment(&segment)?;
        }
        Ok(memory)
    }

    /// 実行ファイルの区画を置く。
    ///
    /// # 契約
    /// - 前: 区画の範囲は空いている @caller
    /// - 拒む: kome の失敗と資源の上限なら `End`
    /// - 後: 区画の内容と、続く 0 のページ
    /// - 変える: self
    /// - 失敗: 変えうる self — 内容を置いた後で止まる
    fn place_segment(&mut self, segment: &Segment) -> Result<(), End> {
        let start = segment.start;
        let middle = start.saturating_add(len64(segment.contents.len()));
        let end = middle.saturating_add(segment.zeroes);
        let prot = if self.read_executes && segment.prot.allows(Access::Read) { segment.prot.with(Access::Execute) } else { segment.prot };
        if start < middle {
            self.space.place(start, middle, prot, &segment.contents)?.map_err(Abort::Limit)?;
            let kind = self.object();
            self.areas.insert(Area { start, end: middle, prot, kind });
        }
        if middle < end {
            self.areas.insert(Area { start: middle, end, prot, kind: Kind::Private });
        }
        Ok(())
    }

    /// 新しく置くものの番号。
    ///
    /// # 契約
    /// - 後: 前に出した番号と違う番号
    /// - 変える: self.objects
    const fn object(&mut self) -> Kind {
        let object = self.objects;
        self.objects = object.wrapping_add(1);
        Kind::Object(object)
    }

    /// 最初のスタック `stack` を置く。`mark` は実行ファイルのスタックの印。
    ///
    /// # 契約
    /// - 拒む: 実行ファイルと重なるか資源の上限か kome の失敗なら `End`
    /// - 後: 文字列のページから 128 KiB 下から利用者の番地の終わりまでが下へ伸びるスタックで、内容がある @test(the_first_stack_is_the_one_linux_makes)
    /// - 変える: self
    /// - 失敗: 変えうる self — 置いた後で書けずに止まる
    pub(crate) fn place_stack(&mut self, stack: &Stack, mark: StackMark) -> Result<(), End> {
        let end = self.abi.task_end();
        let wanted = page_down(stack.strings).saturating_sub(STACK_EXTRA);
        let start = wanted.max(end.saturating_sub(STACK_LIMIT)).min(page_down(stack.pointer));
        let runs = self.read_executes || mark == StackMark::Executable;
        let prot = if runs { Prot::READ_WRITE_EXECUTE } else { Prot::READ_WRITE };
        if self.areas.overlaps(start, end) {
            return Err(End::BadImage(Malformed::Overlap));
        }
        self.areas.insert(Area { start, end, prot, kind: Kind::Stack });
        if self.copy_out(stack.pointer, &stack.bytes)? == stack.bytes.len() { Ok(()) } else { Err(state("置いたばかりのスタックへ書けない")) }
    }

    /// 引数の権限の旗を、このプロセスの権限にする。
    ///
    /// # 契約
    /// - 後: `bits` の権限。読めるページを実行できるプロセスなら、読む旗は実行も含む
    ///
    /// 篩型で絞らない: 旗はどのビットの組でも
    #[flux_rs::spec(fn(&Self, u32) -> Prot)]
    const fn asked(&self, bits: u32) -> Prot {
        if self.read_executes && bits & PROT_READ != 0 { protection(bits | PROT_EXEC) } else { protection(bits) }
    }

    /// 内容を置いていない番地 `at` への `access` を、できるなら許されるようにする: スタックの下ならそこまで伸ばし、使われていて
    /// 権限もあれば、周りに 0 のページを置く。やり直せるかを返す。
    ///
    /// # 契約
    /// - 前: `at` への `access` は今失敗した @caller
    /// - 拒む: kome の失敗と資源の上限なら `End`
    /// - 後: 使われていて権限もある番地なら、そのページに内容を置いて真。Linux がシグナルにする番地なら偽 @test(memory_calls_match_linux) @test(faults_end_with_the_same_signal_as_linux)
    /// - 変える: self
    /// - 失敗: 変えうる self — 伸ばした後で資源が尽きる
    ///
    /// 篩型で絞らない: 番地はどの値でも (範囲を確かめる)
    #[flux_rs::spec(fn(&mut Self, u64, Access) -> Result<bool, End>)]
    pub(crate) fn touch(&mut self, at: u64, access: Access) -> Result<bool, End> {
        let page = page_down(at);
        let Some(found) = self.areas.at_or_above(page) else { return Ok(false) };
        if found.start > page && !self.grow(found, page) {
            return Ok(false);
        }
        if !found.prot.allows(access) {
            return Ok(false);
        }
        let window = page.saturating_sub(page % WINDOW);
        self.space.populate(page, window.max(found.start.min(page)), window.saturating_add(WINDOW).min(found.end), found.prot)?;
        Ok(true)
    }

    /// スタック `area` を、すぐ下の空きの `to` まで伸ばす。伸ばせたかを返す。
    ///
    /// # 契約
    /// - 後: 下へ伸びる範囲で、大きさの上限と下の隙間を守れるなら、`to` まで伸ばして真 @test(faults_end_with_the_same_signal_as_linux)
    /// - 変える: self.areas
    ///
    /// 篩型で絞らない: 番地はどの値でも (範囲を確かめる)
    #[flux_rs::spec(fn(&mut Self, Area, u64) -> bool)]
    fn grow(&mut self, area: Area, to: u64) -> bool {
        let crowded = self.areas.below(to).is_some_and(|near| near.kind != Kind::Stack && is_accessible(near.prot) && to.saturating_sub(near.end) < GUARD_GAP);
        if area.kind != Kind::Stack || to < self.raised || area.end.saturating_sub(to) > STACK_LIMIT || crowded {
            return false;
        }
        self.areas.extend_down(area.start, to);
        true
    }

    /// ゲストの `at` から `out` の長さだけ読む。触れられない番地に当たれば、その前までの長さを返す。
    ///
    /// # 契約
    /// - 拒む: メモリの経路の障害か kome の失敗なら `End`
    /// - 後: 先頭から読めた長さ。利用者の番地の終わりを越える範囲なら 0。スタックの下に触れたら伸ばして続ける @test(sort_orders_like_linux)
    /// - 変える: out, self
    /// - 失敗: 変えうる out, self — 前の部分を読んだ後で止まる
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (写すだけ)
    #[flux_rs::spec(fn(&mut Self, u64, &mut [u8]) -> Result<usize, End>)]
    pub(crate) fn copy_in(&mut self, at: u64, out: &mut [u8]) -> Result<usize, End> {
        if !self.abi.reaches(at, len64(out.len())) {
            return Ok(0);
        }
        let mut done = 0usize;
        while done < out.len() {
            let Some(from) = at.checked_add(len64(done)) else { break };
            let until = done.saturating_add(within_page(from, out.len().saturating_sub(done)));
            let Some(piece) = out.get_mut(done..until) else { break };
            let done_piece = self.space.read(from, piece)?;
            if done_piece {
                done = until;
            } else if !self.touch(from, Access::Read)? {
                break;
            }
        }
        Ok(done)
    }

    /// ゲストの `at` から `data` を書く。触れられない番地に当たれば、その前までの長さを返す。
    ///
    /// # 契約
    /// - 拒む: メモリの経路の障害か kome の失敗なら `End`
    /// - 後: 先頭から書けた長さ。利用者の番地の終わりを越える範囲なら 0。スタックの下に触れたら伸ばして続ける @test(sort_orders_like_linux)
    /// - 変える: self
    /// - 失敗: 変えうる self — 前の部分を書いた後で止まる
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (写すだけ)
    #[flux_rs::spec(fn(&mut Self, u64, &[u8]) -> Result<usize, End>)]
    pub(crate) fn copy_out(&mut self, at: u64, data: &[u8]) -> Result<usize, End> {
        if !self.abi.reaches(at, len64(data.len())) {
            return Ok(0);
        }
        let mut done = 0usize;
        while done < data.len() {
            let Some(to) = at.checked_add(len64(done)) else { break };
            let until = done.saturating_add(within_page(to, data.len().saturating_sub(done)));
            let Some(piece) = data.get(done..until) else { break };
            let done_piece = self.space.write(to, piece)?;
            if done_piece {
                done = until;
            } else if !self.touch(to, Access::Write)? {
                break;
            }
        }
        Ok(done)
    }

    /// 端 `edges` のうち、使われている範囲の途中にあるものの数だけ範囲を増やしても、上限に収まるか。
    ///
    /// # 契約
    /// - 後: 切った後の数が上限以下なら真 @test(sake-linux mman::tests::the_number_of_areas_is_limited)
    ///
    /// 篩型で絞らない: 番地はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&Self, [u64; 2]) -> bool)]
    fn can_split(&self, edges: [u64; 2]) -> bool {
        let cuts = edges.into_iter().filter(|edge| self.areas.at_or_above(*edge).is_some_and(|area| area.start < *edge)).count();
        cuts == 0 || self.areas.count().saturating_add(cuts) <= self.area_limit
    }

    /// `start` から `end` までを空ける。
    ///
    /// # 契約
    /// - 前: 範囲はページの境で、空でない @caller
    /// - 拒む: kome の失敗なら `Failure::End`、範囲の数か資源の上限を超えるなら ENOMEM
    /// - 後: 範囲は使われていない
    /// - 変える: self
    /// - 失敗: 変えうる self — 上限を超えるなら何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&mut Self, u64, u64) -> Result<(), Failure>)]
    fn remove(&mut self, start: u64, end: u64) -> Result<(), Failure> {
        // 途中を抜く (両端が同じ範囲の中) ときだけ、範囲の数が増える。
        let hole = self.areas.at_or_above(start).is_some_and(|area| area.start < start && end < area.end);
        if hole && self.areas.count() >= self.area_limit {
            return Err(Errno::NoMemory.into());
        }
        self.space.unmap(start, end)?.map_err(no_memory)?;
        self.areas.remove(start, end);
        Ok(())
    }

    /// munmap(2)。
    ///
    /// # 契約
    /// - 拒む: `at` がページの境でない、範囲が利用者の番地を超える、長さが 0 なら EINVAL
    /// - 後: 範囲には何も対応していない。初めから何も無くてもよい @test(memory_calls_match_linux)
    /// - 変える: self
    /// - 失敗: 変えうる self — 途中で資源が尽きる @test(memory_calls_match_linux)
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u64, u64) -> Result<u64, Failure>)]
    pub fn unmap(&mut self, at: u64, len: u64) -> Result<u64, Failure> {
        let (start, limit) = (self.abi.untagged(at), self.abi.task_end());
        if page_down(start) != start || start > limit || len > limit.wrapping_sub(start) || len == 0 {
            return Err(Errno::Invalid.into());
        }
        self.remove(start, start.saturating_add(page_up(len)))?;
        Ok(0)
    }

    /// mprotect(2)。
    ///
    /// # 契約
    /// - 拒む: `at` がページの境でないか知らない権限なら EINVAL、範囲に対応の無い所があるか、機械のメモリより多くを書けるようにすれば ENOMEM、伸びる端までの変更なら扱わない使い方
    /// - 後: 範囲の権限は `rights` のもの @test(memory_calls_match_linux)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所の前までは変わっている (Linux と同じ) @test(memory_calls_match_linux)
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u64, u64, u64) -> Result<u64, Failure>)]
    pub fn protect(&mut self, at: u64, len: u64, rights: u64) -> Result<u64, Failure> {
        let bits = low32(rights);
        let growing = bits & (PROT_GROWSDOWN | PROT_GROWSUP);
        if growing == PROT_GROWSDOWN | PROT_GROWSUP {
            return Err(Errno::Invalid.into());
        }
        let start = self.abi.untagged(at);
        if page_down(start) != start {
            return Err(Errno::Invalid.into());
        }
        if len == 0 {
            return Ok(0);
        }
        // 長さをページへ切り上げると 64 ビットを溢れる範囲は、権限を見る前に断られる。
        let Some(end) = start.checked_add(page_up(len)).filter(|_| len <= page_down(u64::MAX)) else { return Err(Errno::NoMemory.into()) };
        let bits = bits & !growing;
        if u64::from(low32(rights)) != rights || bits & !(PROT_READ | PROT_WRITE | PROT_EXEC | PROT_SEM) != 0 {
            return Err(Errno::Invalid.into());
        }
        if growing != 0 {
            return Err(Failure::Unsupported(Case::GrowingProtection));
        }
        if !self.can_split([start, end]) {
            return Err(Errno::NoMemory.into());
        }
        let prot = self.asked(bits);
        // 一つの範囲の、新しく書けるようにする部分が機械のメモリより多ければ、その前で止まる。
        let too_large = self.areas.as_slice().iter().find(|area| {
            let part = area.end.min(end).saturating_sub(area.start.max(start));
            area.kind == Kind::Private && prot.allows(Access::Write) && !area.prot.allows(Access::Write) && part > MACHINE_MEMORY
        });
        let reach = too_large.map_or(end, |area| area.start.max(start));
        let covered = self.areas.protect(start, reach, prot);
        if covered > start {
            self.space.protect(start, covered, prot)?.map_err(|resource| Failure::from(Abort::Limit(resource)))?;
        }
        if covered < end { Err(Errno::NoMemory.into()) } else { Ok(0) }
    }

    /// mmap2(2) の、ファイルの無いマッピング。`file` は、引数の記述子が開いていればその向き。
    ///
    /// # 契約
    /// - 拒む: Linux と同じ順に、開いていない記述子なら EBADF、長さが 0 か正しくない種類・番地なら EINVAL、低すぎる番地なら EPERM、上書きしない指定で塞がっていれば EEXIST、空きか資源が無いか、機械のメモリより多くを書けるようにすれば ENOMEM、標準の入出力なら [`refused_pipe`] の答え。大きなページ・メモリに留める・下へ伸びる指定は扱わない使い方
    /// - 後: `bits` の権限の 0 のページを置いた番地。決まった番地が errno の値と同じなら、何も置かずにその値 @test(memory_calls_match_linux)
    /// - 変える: self
    /// - 失敗: 変えうる self — 決まった番地へ置くとき、前の対応を外した後で資源が尽きる @test(memory_calls_match_linux)
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u64, u64, u32, u32, Option<Direction>) -> Result<u64, Failure>)]
    pub fn map(&mut self, hint: u64, len: u64, bits: u32, flags: u32, file: Option<Direction>) -> Result<u64, Failure> {
        let anonymous = flags & MAP_ANONYMOUS != 0;
        if !anonymous && file.is_none() {
            return Err(Errno::BadDescriptor.into());
        }
        if anonymous && flags & MAP_HUGETLB != 0 {
            return Err(Failure::Unsupported(Case::HugePages));
        }
        if len == 0 {
            return Err(Errno::Invalid.into());
        }
        if self.areas.count() > self.area_limit {
            return Err(Errno::NoMemory.into());
        }
        let bytes = page_up(len);
        let replaces = flags & MAP_FIXED_NOREPLACE == 0;
        let chosen = flags & MAP_FIXED != 0 || !replaces;
        if bytes > self.abi.longest(self.lowest) {
            return Err(Errno::NoMemory.into());
        }
        // カーネルの中で失敗を表す値 (-4095 から -1) と同じ番地は、失敗として、そのままゲストへ返る。
        if chosen && hint > ERRORS {
            return Ok(hint);
        }
        let start = if chosen { self.fixed(hint, bytes)? } else { self.place_for(hint, bytes, flags & MAP_TYPE != MAP_SHARED)? };
        let end = start.saturating_add(bytes);
        let occupied = self.areas.overlaps(start, end);
        if !replaces && occupied {
            return Err(Errno::Exists.into());
        }
        if flags & MAP_LOCKED != 0 {
            return Err(Failure::Unsupported(Case::Locked));
        }
        let kind = flags & MAP_TYPE;
        if let Some(direction) = file.filter(|_| !anonymous) {
            return Err(refused_pipe(direction, kind, bits));
        }
        if kind != MAP_SHARED && kind != MAP_PRIVATE {
            return Err(Errno::Invalid.into());
        }
        if flags & MAP_GROWSDOWN != 0 {
            return Err(if kind == MAP_SHARED { Errno::Invalid.into() } else { Failure::Unsupported(Case::GrowsDown) });
        }
        let (prot, reserves) = (self.asked(bits), flags & MAP_NORESERVE == 0);
        if reserves && (kind == MAP_SHARED || prot.allows(Access::Write)) && bytes > MACHINE_MEMORY {
            return Err(Errno::NoMemory.into());
        }
        if occupied {
            self.remove(start, end)?;
        }
        let kind = match kind {
            MAP_SHARED => self.object(),
            _ if reserves => Kind::Private,
            _ => Kind::Unreserved,
        };
        self.areas.insert(Area { start, end, prot, kind });
        Ok(start)
    }

    /// `start` から `end` までと、その上のスタックの下の隙間が空いているか。
    ///
    /// # 契約
    /// - 後: 使われている所にも、スタックの下の隙間にも重ならなければ真 @test(memory_calls_match_linux)
    ///
    /// 篩型で絞らない: 番地はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&Self, u64, u64) -> bool)]
    fn is_clear(&self, start: u64, end: u64) -> bool {
        self.areas.at_or_above(start).is_none_or(|area| end <= area.guarded_start(GUARD_GAP))
    }

    /// 決まった番地 `start` を確かめる。
    ///
    /// # 契約
    /// - 拒む: 利用者の番地を超えれば ENOMEM、ページの境でなければ EINVAL、置ける最も低い番地より低ければ EPERM
    /// - 後: `start`
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&Self, u64, u64) -> Result<u64, Failure>)]
    const fn fixed(&self, start: u64, bytes: u64) -> Result<u64, Failure> {
        if start.saturating_add(bytes) > self.abi.task_end() {
            return Err(Failure::Errno(Errno::NoMemory));
        }
        if page_down(start) != start {
            return Err(Failure::Errno(Errno::Invalid));
        }
        if start < self.lowest {
            return Err(Failure::Errno(Errno::NotPermitted));
        }
        Ok(start)
    }

    /// `bytes` バイトが入る空き。上から下へ探し、無ければ下から上へ探す。
    ///
    /// # 契約
    /// - 拒む: 入る空きが無ければ `None`
    /// - 後: 使われている所にも、スタックの下の隙間にも重ならない先頭 @test(memory_calls_match_linux)
    ///
    /// 篩型で絞らない: 長さはどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&Self, u64) -> Option<u64>)]
    fn free(&self, bytes: u64) -> Option<u64> {
        let areas = self.areas.as_slice();
        highest_gap(areas, GUARD_GAP, SEARCH_LOWEST, self.abi.mmap_base(), bytes).or_else(|| lowest_gap(areas, GUARD_GAP, self.abi.bottom_up_base(), self.abi.task_end(), bytes))
    }

    /// 望む番地 `hint` (0 なら無し) から、`bytes` バイトを置く番地を決める。`private` は、このプロセスだけのページか。
    ///
    /// # 契約
    /// - 拒む: 入る空きが無ければ ENOMEM
    /// - 後: 望む番地が空いていればそのページ、そうでなければ最も高い空き。望む番地が無く、大きなページの倍数の長さなら、その境に揃える @test(sake-linux mman::tests::arm64_places_memory_where_linux_does)
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&Self, u64, u64, bool) -> Result<u64, Failure>)]
    fn place_for(&self, hint: u64, bytes: u64, private: bool) -> Result<u64, Failure> {
        let limit = self.abi.task_end();
        let hint = page_down(hint);
        if hint != 0 {
            let start = hint.max(self.raised);
            let end = start.saturating_add(bytes);
            if end <= limit && self.is_clear(start, end) {
                return Ok(start);
            }
        }
        let huge = self.abi.huge_page().filter(|huge| hint == 0 && private && bytes.checked_rem(*huge) == Some(0));
        huge.and_then(|huge| self.free(bytes.checked_add(huge)?).map(|start| highest_aligned(start, huge)))
            .or_else(|| self.free(bytes))
            .ok_or(Failure::Errno(Errno::NoMemory))
            .and_then(|start| if start < self.lowest { Err(Failure::Errno(Errno::NotPermitted)) } else { Ok(start) })
    }

    /// brk(2)。置けなければ今の値を返す (失敗を表す値は無い)。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `End`
    /// - 後: 動かせれば `to`、動かせなければ今までの値。広げた所は 0 @test(memory_calls_match_linux)
    /// - 変える: self
    /// - 失敗: 変えうる self — 外すか置く途中で止まる @test(memory_calls_match_linux)
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u64) -> Result<u64, End>)]
    pub fn set_break(&mut self, to: u64) -> Result<u64, End> {
        let now = self.break_now;
        if to < self.break_start {
            return Ok(now);
        }
        let (old, new) = (page_up(self.break_now), page_up(to));
        if new < old {
            match self.remove(new, old) {
                Ok(()) => {}
                Err(Failure::Errno(_)) => return Ok(now),
                Err(Failure::End(end)) => return Err(end),
                Err(Failure::Unsupported(_) | Failure::Killed(_)) => return Err(state("対応を外すだけの操作が扱えない使い方になった")),
            }
        } else if new > old {
            let reach = new.saturating_add(PAGE_BYTES);
            let blocked = new > self.abi.task_end() || !self.is_clear(old, reach);
            if blocked || new.saturating_sub(old) > MACHINE_MEMORY || self.areas.count() > self.area_limit {
                return Ok(now);
            }
            self.areas.insert(Area { start: old, end: new, prot: self.asked(PROT_READ | PROT_WRITE), kind: Kind::Private });
        }
        self.break_now = to;
        Ok(to)
    }
}

/// 標準の入出力 (パイプ) を対応づけようとしたときの答え。
///
/// # 契約
/// - 後: 向きの合わない権限なら EACCES、種類が正しくなければ EINVAL、他は ENODEV。実行できる対応づけと MAP_SHARED_VALIDATE は扱わない使い方 @test(memory_calls_match_linux)
///
/// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
#[flux_rs::spec(fn(Direction, u32, u32) -> Failure)]
const fn refused_pipe(direction: Direction, kind: u32, bits: u32) -> Failure {
    match kind {
        MAP_SHARED | MAP_PRIVATE | MAP_SHARED_VALIDATE if matches!(direction, Direction::File) => Failure::Unsupported(Case::FileMapping),
        MAP_SHARED | MAP_PRIVATE if bits & PROT_EXEC != 0 => Failure::Unsupported(Case::PipeMapping),
        MAP_SHARED_VALIDATE => Failure::Unsupported(Case::PipeMapping),
        MAP_SHARED | MAP_PRIVATE => match direction {
            Direction::Write => Failure::Errno(Errno::Access),
            Direction::Read if kind == MAP_SHARED && bits & PROT_WRITE != 0 => Failure::Errno(Errno::Access),
            Direction::Read => Failure::Errno(Errno::NoDevice),
            Direction::File => Failure::Unsupported(Case::FileMapping),
        },
        _ => Failure::Errno(Errno::Invalid),
    }
}

/// 読めるページを全て実行できるようにするか。
///
/// # 契約
/// - 後: i386 で、スタックの印が無ければ真 @test(sake-linux mman::tests::only_old_i386_programs_run_what_they_read)
pub(crate) const fn read_executes(abi: Abi, mark: StackMark) -> bool {
    match (abi, mark) {
        (Abi::I386, StackMark::Absent) => true,
        (Abi::I386, StackMark::Executable | StackMark::Data) | (Abi::Arm64, StackMark::Absent | StackMark::Executable | StackMark::Data) => false,
    }
}

/// 資源の上限を ENOMEM にする。
///
/// # 契約
/// - 後: ENOMEM
const fn no_memory(_: Resource) -> Failure {
    Failure::Errno(Errno::NoMemory)
}
