//! 利用者の番地とその上のシステムコール (mmap・munmap・mprotect・msync)。
//!
//! 使われている範囲の表が正で、内容は触れるまで置かない。答えの順と番地の決め方は、本物の macOS 26 の答え (komodaru/kikizake の
//! mac/、組 memory) と同じ。

use kome::{Access, Prot};
use sake::guest::len64;
use sake_cpu::alu::low32;
use sake_files::store::Store;
use sake_files::{FileId, Files, Refusal};
use sake_guestmem::region::Region;
use sake_macho::{END as USER_END, Image, Rights};
use sake_process::abort::Abort;
use sake_process::areas::{Area, Areas, Kind, lowest_gap};
use sake_process::demand::{Demand, Growth};
use sake_process::space::{PAGE_BYTES, Space, granting, page_down};

use crate::end::{Case, End, Signal, Unsupported};
use crate::stack::Taken;

#[cfg(kani)]
mod proofs;

/// 権限の旗。
const PROT_READ: u32 = 1;
const PROT_WRITE: u32 = 2;
const PROT_EXECUTE: u32 = 4;
/// 三つの権限の全て。
const PROT_ANY: u32 = 7;
/// mprotect が断る旗。
const PROT_REFUSED: u32 = 0x80;
/// 今あるページにコードの署名を付ける旗。ページごとの署名と、触れたかに依る。
const PROT_SIGNS: u32 = 0x20;

const MAP_SHARED: u32 = 1;
const MAP_FIXED: u32 = 0x10;
const MAP_ANONYMOUS: u32 = 0x1000;
/// 4 GiB より下に置く。
const MAP_LOW: u32 = 0x8000;
/// 書けないようにして置く (MAP_TPRO)。
const MAP_TPRO: u32 = 0x8_0000;
/// 断らない旗の全て。ファイルの無い対応づけでは、`MAP_OF_FILES` も断る。
const MAP_TAKEN: u32 = 0xE_F7F3;
const MAP_OF_FILES: u32 = 0x6000;
/// ファイルの無い対応づけの記述子は、-1 か、この中のビット (VM_MAKE_TAG の印と、[`TAG_LARGE`] を含む三つの旗)。
const TAGS: u32 = 0xFF01_0006;
/// 大きなページで置く。この範囲では置けない。
const TAG_LARGE: u32 = 0x1_0000;
const NO_FILE: u32 = u32::MAX;

const MS_ASYNC: u32 = 1;
const MS_SYNC: u32 = 0x10;

/// 番地を選ばない対応づけを探し始める、最も低い番地。x86-64 の実行ファイルの page zero は、普通はここまで。
const SEARCH_LOWEST: u64 = 1 << 32;

/// ゲストへ返る失敗か、答えにならない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    /// ファイルの層と同じ失敗。
    Refused(Refusal),
    /// 置く所か、対応の無い番地 (ENOMEM)。
    NoMemory,
    /// 確かめていない使い方。
    Unmeasured(Case),
    /// 実行を止める。
    End(End),
}

impl From<Refusal> for Failure {
    fn from(refusal: Refusal) -> Failure {
        Failure::Refused(refusal)
    }
}

impl From<sake_files::Failure> for Failure {
    fn from(failure: sake_files::Failure) -> Failure {
        match failure {
            sake_files::Failure::Refused(refusal) => Failure::Refused(refusal),
            sake_files::Failure::Unmeasured(case) => Failure::Unmeasured(Case::Files(case)),
            sake_files::Failure::Broken(what) => Failure::End(crate::end::state(what)),
        }
    }
}

impl From<Abort> for Failure {
    fn from(abort: Abort) -> Failure {
        Failure::End(End::from(abort))
    }
}

/// mmap の引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Request {
    /// 番地か、番地の希望。
    pub at: u64,
    /// 長さ。
    pub size: u64,
    /// 権限の旗。
    pub protection: u32,
    /// 種類の旗。
    pub flags: u32,
    /// 記述子か、ファイルが無いときの印。
    pub fd: i32,
    /// ファイルの中の位置。
    pub offset: u64,
}

/// ファイルにまだ内容の無いページの出どころ ([`Kind::Absent`])。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Source {
    number: u32,
    file: FileId,
    /// ファイルの位置 0 に当たる番地 (2^64 で回る)。
    origin: u64,
}

/// 一つのプロセスのメモリ。
pub struct ProcessMemory<R> {
    space: Space<R>,
    areas: Areas,
    /// これより下は page zero で、何も置けない。
    lowest: u64,
    /// 内容の無いページを持つ対応づけ。
    sources: Vec<Source>,
}

/// 権限の旗の権限。書けるか実行できれば、読める。
///
/// # 契約
/// - 後: 読み・書き・実行の旗の権限で、書けるか実行できれば読める @test(memory_answers_as_macos_did)
///
/// 篩型で絞らない: 旗はどのビットの組でも (他のビットは見ない)
#[flux_rs::spec(fn(u32) -> Prot)]
const fn protection(bits: u32) -> Prot {
    granting(bits & PROT_READ != 0, bits & PROT_WRITE != 0, bits & PROT_EXECUTE != 0)
}

/// 実行ファイルの範囲の権限。
///
/// # 契約
/// - 後: 同じ種類のアクセスを許す kome の権限 @test(every_file_ends_as_on_macos)
const fn granted(rights: Rights) -> Prot {
    match rights {
        Rights::None => Prot::NONE,
        Rights::Read => Prot::READ,
        Rights::ReadWrite => Prot::READ_WRITE,
        Rights::ReadExecute => Prot::READ_EXECUTE,
        Rights::All => Prot::READ_WRITE_EXECUTE,
    }
}

/// ページの境の `at` から `size` バイトを含むページの終わり。
///
/// # 契約
/// - 拒む: `at` がページの境でないか、終わりが 64 ビットに収まらなければ `None`
/// - 後: `size` バイトを含む、最も近いページの境 @kani(mac_range_is_its_pages)
///
/// 篩型で絞らない: 番地と長さはどの値でも (ゲストが決める)
#[flux_rs::spec(fn(u64, u64) -> Option<u64>)]
const fn range_end(at: u64, size: u64) -> Option<u64> {
    if page_down(at) != at {
        return None;
    }
    match at.checked_add(size) {
        Some(end) => end.checked_next_multiple_of(PAGE_BYTES),
        None => None,
    }
}

/// どの範囲も伸びない。スタックは初めから全ての大きさがある。
struct Settled;

impl Growth for Settled {
    /// 伸ばさない。
    ///
    /// # 契約
    /// - 後: 何も変えず、偽 @test(every_file_ends_as_on_macos)
    /// - 変える: なし
    ///
    /// 篩型で絞らない: 番地はどの値でも (見ない)
    #[flux_rs::spec(fn(&Self, &mut Areas, Area, u64) -> bool)]
    fn grow(&self, _: &mut Areas, _: Area, _: u64) -> bool {
        false
    }
}

impl<R: Region> ProcessMemory<R> {
    /// 実行ファイルの範囲を置く。スタックの上端をファイルが決めていなければ、`stack` のスタックを `stack_top` まで置く。
    ///
    /// # 契約
    /// - 拒む: kome の失敗と資源の上限なら `End`、範囲がスタックに掛かれば対応範囲の外
    /// - 後: 範囲の内容と続く 0 のページ、塞いだ所の下と 0 のスタック @test(every_file_ends_as_on_macos)
    ///
    /// 篩型で絞らない: 番地はどの値でも (重なれば止まる)
    #[flux_rs::spec(fn(Space<R>, &Image, Taken, u64) -> Result<ProcessMemory<R>, End>)]
    pub fn new(space: Space<R>, image: &Image<'_>, stack: Taken, stack_top: u64) -> Result<ProcessMemory<R>, End> {
        let mut memory = ProcessMemory { space, areas: Areas::default(), lowest: image.lowest, sources: Vec::new() };
        for region in &image.regions {
            let end = region.start.saturating_add(region.size);
            let area = Area { start: region.start, end, prot: granted(region.rights), kind: Kind::Object(0) };
            let filled = range_end(region.start, len64(region.bytes.len())).unwrap_or(end).min(end);
            if region.start < filled {
                memory.space.place(region.start, filled, area.prot, region.bytes)?.map_err(Abort::Limit)?;
            }
            memory.areas.insert(area);
        }
        if image.stack.is_none() {
            if memory.areas.overlaps(stack.start, stack_top) {
                return Err(End::Unsupported(Unsupported::StackTaken));
            }
            let usable = stack_top.saturating_sub(stack.size);
            memory.areas.insert(Area { start: stack.start, end: usable, prot: Prot::NONE, kind: Kind::Object(0) });
            memory.areas.insert(Area { start: usable, end: stack_top, prot: Prot::READ_WRITE, kind: Kind::Object(0) });
        }
        Ok(memory)
    }

    /// 触れるまで内容を置かないメモリとして見る。
    ///
    /// # 契約
    /// - 後: 空いている番地に触れても、何も広がらない
    /// - 変える: self.space, self.areas
    #[flux_rs::spec(fn(&mut Self) -> Demand<R, Settled>)]
    const fn demand(&mut self) -> Demand<'_, R, Settled> {
        Demand { space: &mut self.space, areas: &mut self.areas, grow: Settled }
    }

    /// 内容を置いてある所。スレッドを進めるために借りる。
    ///
    /// # 契約
    /// - 後: 内容を置いてある所を貸す @test(every_file_ends_as_on_macos)
    /// - 変える: self.space
    pub const fn space(&mut self) -> &mut Space<R> {
        &mut self.space
    }

    /// 失敗したアクセスを、できるなら許されるようにする。許されなければ終わらせるシグナル。
    ///
    /// # 契約
    /// - 前: `at` への `access` は今失敗した @caller
    /// - 拒む: kome の失敗と資源の上限なら `End`
    /// - 後: 内容を置いてやり直せるなら `None`、何も対応していなければ SIGSEGV、許されないか内容が無ければ SIGBUS @test(every_file_ends_as_on_macos)
    /// - 変える: self
    /// - 失敗: 変えうる self — 内容を置く途中で止まる @test(memory_out_of_resources_stops)
    ///
    /// 篩型で絞らない: 番地はどの値でも (範囲を確かめる)
    #[flux_rs::spec(fn(&mut Self, u64, Access) -> Result<Option<Signal>, End>)]
    pub fn touch(&mut self, at: u64, access: Access) -> Result<Option<Signal>, End> {
        if self.demand().touch(at, access)? {
            return Ok(None);
        }
        let taken = self.areas.at_or_above(at).is_some_and(|area| area.start <= at);
        Ok(Some(if taken { Signal::Bus } else { Signal::Segmentation }))
    }

    /// ゲストの `at` から `out` の長さだけ読む。触れられない番地に当たれば、その前までの長さを返す。
    ///
    /// # 契約
    /// - 拒む: メモリの経路の障害か kome の失敗なら `Abort`
    /// - 後: 先頭から読めた長さ @test(memory_answers_as_macos_did)
    /// - 変える: out, self
    /// - 失敗: 変えうる out, self — 前の部分を読んだ後で止まる @test(memory_out_of_resources_stops)
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (写すだけ)
    #[flux_rs::spec(fn(&mut Self, u64, &mut [u8]) -> Result<usize, Abort>)]
    pub fn copy_in(&mut self, at: u64, out: &mut [u8]) -> Result<usize, Abort> {
        self.demand().copy_in(at, out)
    }

    /// ゲストの `at` から `data` を書く。触れられない番地に当たれば、その前までの長さを返す。
    ///
    /// # 契約
    /// - 拒む: メモリの経路の障害か kome の失敗なら `Abort`
    /// - 後: 先頭から書けた長さ @test(memory_answers_as_macos_did)
    /// - 変える: self
    /// - 失敗: 変えうる self — 前の部分を書いた後で止まる @test(memory_out_of_resources_stops)
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (写すだけ)
    #[flux_rs::spec(fn(&mut Self, u64, &[u8]) -> Result<usize, Abort>)]
    pub fn copy_out(&mut self, at: u64, data: &[u8]) -> Result<usize, Abort> {
        self.demand().copy_out(at, data)
    }

    /// page zero の番地を求める使い方は、本物で確かめていない。
    ///
    /// # 契約
    /// - 拒む: `at` が置ける最も低い番地より下なら確かめていない使い方
    /// - 後: `at` は page zero の外
    ///
    /// 篩型で絞らない: 番地はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&Self, u64) -> Result<(), Failure>)]
    const fn above_page_zero(&self, at: u64) -> Result<(), Failure> {
        if at < self.lowest { Err(Failure::Unmeasured(Case::PageZero)) } else { Ok(()) }
    }

    /// `start` から `end` までの使われている所を、隙間なく並んでいれば番地の昇順に。
    ///
    /// # 契約
    /// - 拒む: 使われていない所があれば ENOMEM
    /// - 後: 範囲に掛かる全ての範囲 @test(memory_answers_as_macos_did)
    ///
    /// 篩型で絞らない: 番地はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&Self, u64, u64) -> Result<Vec<Area>, Failure>)]
    fn mapped(&self, start: u64, end: u64) -> Result<Vec<Area>, Failure> {
        let mut at = start;
        let mut found = Vec::new();
        while at < end {
            let area = self.areas.at_or_above(at).filter(|area| area.start <= at).ok_or(Failure::NoMemory)?;
            at = area.end;
            found.push(area);
        }
        Ok(found)
    }

    /// `start` から `end` までを空ける。
    ///
    /// # 契約
    /// - 前: 範囲はページの境で、空でない @caller
    /// - 拒む: kome の失敗と資源の上限なら `Failure::End`
    /// - 後: 範囲は使われていない
    /// - 変える: self
    /// - 失敗: 変えうる self — kome が拒めば何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&mut Self, u64, u64) -> Result<(), Failure>)]
    fn clear(&mut self, start: u64, end: u64) -> Result<(), Failure> {
        let end = end.min(USER_END);
        if self.areas.overlaps(start, end) {
            self.space.unmap(start, end)?.map_err(Abort::Limit)?;
            self.areas.remove(start, end);
            let areas = self.areas.as_slice();
            self.sources.retain(|source| areas.iter().any(|area| area.kind == Kind::Absent(source.number)));
        }
        Ok(())
    }

    /// munmap(2)。
    ///
    /// # 契約
    /// - 拒む: `at` がページの境でない、長さが 0、終わりが 64 ビットに収まらないなら EINVAL、page zero なら確かめていない使い方
    /// - 後: 範囲には何も対応していない。初めから何も無くてもよい @test(memory_answers_as_macos_did)
    /// - 変える: self
    /// - 失敗: 変えうる self — 資源の上限なら何も変えない @test(memory_out_of_resources_stops)
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u64, u64) -> Result<(), Failure>)]
    pub fn unmap(&mut self, at: u64, size: u64) -> Result<(), Failure> {
        let end = range_end(at, size).filter(|end| *end > at).ok_or(Refusal::Invalid)?;
        self.above_page_zero(at)?;
        self.clear(at, end)
    }

    /// mprotect(2)。
    ///
    /// # 契約
    /// - 拒む: `at` がページの境でないか断る旗なら EINVAL、対応の無い所があれば ENOMEM。page zero、署名の旗、権限の上限を知らない範囲 (実行ファイルとスタック) に権限を足すのは確かめていない使い方
    /// - 後: 範囲の権限は `bits` のもの @test(memory_answers_as_macos_did)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断れば何も変えない @test(memory_answers_as_macos_did)
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u64, u64, u32) -> Result<(), Failure>)]
    pub fn protect(&mut self, at: u64, size: u64, bits: u32) -> Result<(), Failure> {
        let end = range_end(at, size).ok_or(Refusal::Invalid)?;
        if end == at {
            return Ok(());
        }
        self.above_page_zero(at)?;
        // (先頭のページだけは、旗より先に見る)
        self.mapped(at, at.saturating_add(1))?;
        if bits & PROT_REFUSED != 0 {
            return Err(Refusal::Invalid.into());
        }
        if bits & PROT_SIGNS != 0 {
            return Err(Failure::Unmeasured(Case::Signing));
        }
        let prot = protection(bits);
        let raises = |area: &Area| [Access::Read, Access::Write, Access::Execute].into_iter().any(|access| prot.allows(access) && !area.prot.allows(access));
        if self.mapped(at, end)?.iter().any(|area| area.kind == Kind::Object(0) && raises(area)) {
            return Err(Failure::Unmeasured(Case::MaximumProtection));
        }
        self.space.protect(at, end, prot)?.map_err(Abort::Limit)?;
        self.areas.protect(at, end, prot);
        Ok(())
    }

    /// msync(2)。共有する対応づけは無いので、書き戻すものは無い。
    ///
    /// # 契約
    /// - 拒む: `at` がページの境でない、長さが 0、相いれない旗なら EINVAL、対応の無い所があれば ENOMEM、page zero なら確かめていない使い方
    /// - 後: 範囲の全てが対応している @test(memory_answers_as_macos_did)
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&Self, u64, u64, u32) -> Result<(), Failure>)]
    pub fn sync(&self, at: u64, size: u64, flags: u32) -> Result<(), Failure> {
        let end = range_end(at, size).filter(|end| *end > at).ok_or(Refusal::Invalid)?;
        if flags & MS_ASYNC != 0 && flags & MS_SYNC != 0 {
            return Err(Refusal::Invalid.into());
        }
        self.above_page_zero(at)?;
        self.mapped(at, end).map(|_| ())
    }

    /// mmap(2)。
    ///
    /// # 契約
    /// - 拒む: macOS と同じ順に、正しくない長さ・旗・番地・印なら EINVAL、開いていない記述子なら EBADF、開き方の許さない権限なら EACCES、置く所が無ければ ENOMEM。ファイルとの共有と、4 GiB より下と page zero は確かめていない使い方
    /// - 後: 置いた番地 (ファイルなら、ページの中の位置を足す)。長さが 0 なら何も置かずに 0。ファイルの内容は今のもので、後の書き込みは見えない @test(memory_answers_as_macos_did)
    /// - 変える: self, files
    /// - 失敗: 変えうる self, files — 決まった番地へ置くとき、前の対応を外した後で資源が尽きる @test(memory_out_of_resources_stops)
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn<S>(&mut Self, &mut Files<S>, Request) -> Result<u64, Failure>)]
    pub fn map<S: Store>(&mut self, files: &mut Files<S>, request: Request) -> Result<u64, Failure> {
        let Request { at, size, protection: bits, flags, fd, offset } = request;
        let within = offset % PAGE_BYTES;
        let from = offset.saturating_sub(within);
        // (ファイルの中の終わりも、符号の無い数として回らないこと)
        let bytes = size.checked_add(within).and_then(|size| size.checked_next_multiple_of(PAGE_BYTES)).filter(|bytes| size == 0 || from.checked_add(*bytes).is_some()).ok_or(Refusal::Invalid)?;
        let (anonymous, fixed) = (flags & MAP_ANONYMOUS != 0, flags & MAP_FIXED != 0);
        if flags & !MAP_TAKEN != 0 || anonymous && flags & MAP_OF_FILES != 0 {
            return Err(Refusal::Invalid.into());
        }
        let start = at.wrapping_sub(within);
        if fixed && (page_down(start) != start || start.checked_add(bytes).is_none()) {
            return Err(Refusal::Invalid.into());
        }
        let tag = low32(u64::from(fd.cast_unsigned()));
        let file = if anonymous {
            if tag != NO_FILE && tag & !TAGS != 0 {
                return Err(Refusal::Invalid.into());
            }
            None
        } else {
            let file = files.file(fd)?.ok_or(Refusal::Invalid)?;
            let (access, shared) = (files.opened(fd)?.access, flags & MAP_SHARED != 0);
            let bits = bits & PROT_ANY;
            if shared && !access.writes() && bits & PROT_WRITE != 0 || bits != 0 && !access.reads() {
                return Err(Refusal::Denied.into());
            }
            Some(file)
        };
        if size == 0 {
            return Ok(0);
        }
        if file.is_some() && flags & MAP_SHARED != 0 {
            return Err(Failure::Unmeasured(Case::SharedFile));
        }
        if anonymous && tag != NO_FILE && tag & TAG_LARGE != 0 {
            return Err(Failure::NoMemory);
        }
        let wish = if fixed { start } else { at };
        if wish < SEARCH_LOWEST && (fixed || wish != 0 || flags & MAP_LOW != 0) {
            return Err(Failure::Unmeasured(Case::LowAddress));
        }
        self.above_page_zero(if fixed { start } else { u64::MAX })?;
        if flags & MAP_LOW != 0 {
            return Err(Failure::NoMemory);
        }
        let start = if fixed { start } else { self.room(at, bytes).ok_or(Failure::NoMemory)? };
        let end = start.checked_add(bytes).filter(|end| *end <= USER_END).ok_or(Failure::NoMemory)?;
        self.clear(start, end)?;
        let prot = protection(if flags & MAP_TPRO != 0 { bits & !PROT_WRITE } else { bits });
        let Some(file) = file else {
            self.areas.insert(Area { start, end, prot, kind: Kind::Private });
            return Ok(start);
        };
        let number = (0..=u32::MAX).find(|number| self.sources.iter().all(|source| source.number != *number)).unwrap_or(u32::MAX);
        self.areas.insert(Area { start, end, prot, kind: Kind::Absent(number) });
        self.sources.push(Source { number, file, origin: start.wrapping_sub(from) });
        self.follow(files)?;
        Ok(start.saturating_add(within))
    }

    /// 番地 `wish` から上の、`bytes` バイトが入る最初の空き。`wish` が 0 なら、置ける最も低い番地から。
    ///
    /// # 契約
    /// - 拒む: 入る空きが無ければ `None`
    /// - 後: `wish` 以上のページの境で、どの使われている範囲とも重ならない @test(memory_answers_as_macos_did)
    ///
    /// 篩型で絞らない: 番地と長さはどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&Self, u64, u64) -> Option<u64>)]
    fn room(&self, wish: u64, bytes: u64) -> Option<u64> {
        let low = wish.checked_next_multiple_of(PAGE_BYTES)?.max(SEARCH_LOWEST).max(self.lowest);
        lowest_gap(self.areas.as_slice(), 0, low, USER_END, bytes)
    }

    /// 対応づけたファイルに新しく内容のできたページを、その内容で置く。ファイルの内容を変えた後に必ず呼ぶ。
    ///
    /// # 契約
    /// - 拒む: ファイルの層の失敗、kome の失敗と資源の上限なら `Failure`
    /// - 後: ファイルの終わりを含むページまでは、今の内容か、前に置いた内容がある @test(memory_answers_as_macos_did)
    /// - 変える: self, files
    /// - 失敗: 変えうる self, files — 前のページを置いた後で止まる @test(memory_out_of_resources_stops)
    pub fn follow<S: Store>(&mut self, files: &mut Files<S>) -> Result<(), Failure> {
        if self.sources.is_empty() {
            return Ok(());
        }
        let absent: Vec<(Area, Source)> = self.areas.as_slice().iter().filter_map(|area| Some((*area, *self.sources.iter().find(|source| area.kind == Kind::Absent(source.number))?))).collect();
        for (area, source) in absent {
            let from = area.start.wrapping_sub(source.origin);
            let left = files.length(source.file)?.saturating_sub(from).min(area.end.saturating_sub(area.start));
            if left == 0 {
                continue;
            }
            let mut contents = Vec::new();
            room(&mut contents, usize::try_from(left).map_err(|_| Abort::Limit(kome::Resource::HostMemory))?)?;
            files.contents(source.file, from, &mut contents)?;
            let end = area.start.saturating_add(left).checked_next_multiple_of(PAGE_BYTES).unwrap_or(area.end).min(area.end);
            self.space.place(area.start, end, area.prot, &contents)?.map_err(Abort::Limit)?;
            self.areas.remove(area.start, end);
            self.areas.insert(Area { end, kind: Kind::Private, ..area });
        }
        Ok(())
    }
}

/// `data` を、後ろに 0 を足して `size` バイトまで伸ばす。
///
/// # 契約
/// - 前: `size` は今の長さ以上 @caller
/// - 拒む: ホストのメモリに置けなければ資源の上限
/// - 後: 長さは `size` で、今までの内容は同じ
/// - 変える: data
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 篩型は Vec の長さを持たない
#[flux_rs::spec(fn(&mut Vec<u8>, usize) -> Result<(), Abort>)]
pub(crate) fn room(data: &mut Vec<u8>, size: usize) -> Result<(), Abort> {
    data.try_reserve(size.saturating_sub(data.len())).map_err(|_| Abort::Limit(kome::Resource::HostMemory))?;
    data.resize(size, 0);
    Ok(())
}

#[cfg(test)]
mod tests {
    use kome::{AddrWidth, InstanceId, Kernel, Limits};
    use sake_files::store::InMemory;
    use sake_files::{Access, Create, Identity, LastLink, Open, Path, Rules, Start, Status, Time};
    use sake_guestmem::region::VecRegion;

    use super::*;

    /// 内容を待つページが全て無くなった対応づけの出どころは、残らない。
    #[test]
    fn sources_last_as_long_as_their_pages() {
        let identity = Identity { user: 501, group: 20 };
        let mut files = Files::new(Rules::MACOS, Start { identity, root: identity, mode: 0o700, mask: 0, descriptors: 8, now: Time::default() }, InMemory::new(1 << 20));
        let how = Open { access: Access::ReadWrite, status: Status::NONE, create: Create::New(0o600), link: LastLink::Follow, truncate: false, directory: false, largest: None, close_on_exec: false, kept: 0 };
        let fd = files.open(Path::here(b"f"), how).unwrap();
        let space = Space::new(Kernel::new(InstanceId::new(1), Limits::DEFAULT).unwrap().0, AddrWidth::Bits64, VecRegion::default()).unwrap();
        let mut memory = ProcessMemory { space, areas: Areas::default(), lowest: SEARCH_LOWEST, sources: Vec::new() };
        let request = Request { at: 0, size: 2 * PAGE_BYTES, protection: PROT_READ, flags: 2, fd, offset: 0 };
        let (first, second) = (memory.map(&mut files, request).unwrap(), memory.map(&mut files, request).unwrap());
        let numbers = |memory: &ProcessMemory<VecRegion>| memory.sources.iter().map(|source| source.number).collect::<Vec<_>>();
        assert_eq!(numbers(&memory), [0, 1]);
        // 半分だけ外しても、残りのページが内容を待つ
        memory.unmap(first, PAGE_BYTES).unwrap();
        assert_eq!(numbers(&memory), [0, 1]);
        memory.unmap(first + PAGE_BYTES, PAGE_BYTES).unwrap();
        assert_eq!(numbers(&memory), [1]);
        // 空いた番号から使う
        assert_eq!(memory.map(&mut files, request), Ok(first));
        assert_eq!(numbers(&memory), [1, 0]);
        memory.unmap(first, second + 2 * PAGE_BYTES - first).unwrap();
        assert_eq!(numbers(&memory), []);
    }
}
