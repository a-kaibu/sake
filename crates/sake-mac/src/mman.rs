//! 利用者の番地とその上のシステムコール (mmap・munmap・mprotect・msync)。
//!
//! 使われている範囲の表が正で、内容は触れるまで置かない。答えの順と番地の決め方は、本物の macOS 26 の答え (komodaru/kikizake の
//! mac/、組 memory) と同じ。

use kome::{Access, Prot};
use sake_mem::guest::len64;
use sake_files::store::Store;
use sake_files::{FileId, Files, Refusal};
use sake_guestmem::region::Region;
use sake_macho::{Image, Rights};
use sake_num::{Absent, OrAbsent as _};
use sake_process::abort::Abort;
use sake_process::areas::{Area, Areas, Kind, Marks};
use sake_process::demand::Demand;
use sake_process::space::{PAGE_BYTES, Space, Allowed, granting, page_down};

use crate::end::{Case, End, Linkage, Signal, Unsupported};
use crate::shares::{Shares, Touching};
use crate::stack::Taken;

mod change;
#[cfg(kani)]
mod proofs;
mod request;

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
/// 書けないようにして置く (MAP_TPRO)。
const MAP_TPRO: u32 = 0x8_0000;

const MS_ASYNC: u32 = 1;
const MS_SYNC: u32 = 0x10;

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
            sake_files::Failure::Unnamed(_) => Failure::Unmeasured(Case::Files(sake_files::Case::Processes)),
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
pub struct ProcessMemory<'a, R> {
    /// 内容を置いてある所。
    pub space: Space<'a, R>,
    /// 使われている所。
    pub layout: &'a mut Layout,
}

/// 一つのプロセスの番地の使い方。内容は [`Space`] が持つ。
#[derive(Debug)]
pub struct Layout {
    areas: Areas,
    /// これより下は page zero で、何も置けない。
    lowest: u64,
    /// 内容の無いページを持つ対応づけ。
    sources: Vec<Source>,
    /// ファイルと内容を共有する対応づけ。
    shares: Shares,
}

/// 権限の旗の権限。書けるか実行できれば、読める。
///
/// # 契約
/// - 後: 読み・書き・実行の旗の権限で、書けるか実行できれば読める @test(memory_answers_as_macos_did)
const fn protection(bits: u32) -> Prot {
    granting(Allowed { read: bits & PROT_READ != 0, write: bits & PROT_WRITE != 0, execute: bits & PROT_EXECUTE != 0 })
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
const fn range_end(at: u64, size: u64) -> Option<u64> {
    if page_down(at) != at {
        return None;
    }
    match at.checked_add(size) {
        Some(end) => end.checked_next_multiple_of(PAGE_BYTES),
        None => None,
    }
}

impl Layout {
    /// 何も置いていない番地。`lowest` より下は page zero。
    #[must_use]
    pub fn new(lowest: u64) -> Layout {
        Layout { areas: Areas::default(), lowest, sources: Vec::new(), shares: Shares::default() }
    }

    /// `fork` した子の番地の使い方。ファイルと内容を共有する対応づけは写せない (`None`)。
    ///
    /// # 契約
    /// - 後: 共有する対応づけが無ければ、親と同じ使い方 @test(processes_spawn_as_on_macos)
    #[must_use]
    pub(crate) fn forked(&self) -> Option<Layout> {
        self.shares.is_empty().then(|| Layout { areas: self.areas.clone(), lowest: self.lowest, sources: self.sources.clone(), shares: Shares::default() })
    }
}

impl<R: Region> ProcessMemory<'_, R> {
    /// 実行ファイルの範囲を置く。スタックの上端をファイルが決めていなければ、`stack` のスタックを `stack_top` まで置く。
    ///
    /// # 契約
    /// - 拒む: kome の失敗と資源の上限なら `End`、範囲がスタックに掛かれば対応範囲の外
    /// - 後: 範囲の内容と続く 0 のページ、塞いだ所の下と 0 のスタック @test(every_file_ends_as_on_macos)
    pub fn place(&mut self, image: &Image<'_>, stack: Taken, stack_top: u64) -> Result<(), End> {
        for region in &image.regions {
            let end = region.start.saturating_add(region.size);
            let area = Area { start: region.start, end, prot: granted(region.rights), kind: Kind::Object(0), locked: false, marks: Marks::default() };
            let filled = range_end(region.start, len64(region.bytes.len())).absent(Absent::OutOfRange, end).min(end);
            if region.start < filled {
                self.space.place(&(region.start..filled), area.prot, region.bytes)?.map_err(Abort::Limit)?;
            }
            self.layout.areas.insert(area);
        }
        if image.stack.is_none() {
            if self.layout.areas.overlaps(&(stack.start..stack_top)) {
                return Err(End::Unsupported(Unsupported::StackTaken));
            }
            let usable = stack_top.saturating_sub(stack.size);
            self.layout.areas.insert(Area { start: stack.start, end: usable, prot: Prot::NONE, kind: Kind::Object(0), locked: false, marks: Marks::default() });
            self.layout.areas.insert(Area { start: usable, end: stack_top, prot: Prot::READ_WRITE, kind: Kind::Object(0), locked: false, marks: Marks::default() });
        }
        Ok(())
    }

    /// 触れるまで内容を置かないメモリとして見る。
    const fn demand<'a, S: Store>(&'a mut self, files: &'a mut Files<S>) -> Demand<'a, R, Touching<'a, S>> {
        Demand { space: self.space.again(), areas: &mut self.layout.areas, grow: Touching { shares: &mut self.layout.shares, files } }
    }

    /// 自前の libSystem を置く: `at` から一枚のコードの頁 `code` と、次の一枚の 0 のデータの頁。
    ///
    /// # 契約
    /// - 拒む: kome の失敗と資源の上限なら `End`、実行ファイルの範囲に掛かれば対応範囲の外
    /// - 後: 読んで実行できるコードの頁と、読み書きできるデータの頁 @test(a_dynamic_command_calls_libsystem)
    /// - 失敗: 変えうる self — 始める前なので、実行は終わる
    pub(crate) fn library(&mut self, at: u64, code: &[u8]) -> Result<(), End> {
        let data = at.saturating_add(len64(sake_mac_core::libsystem::PAGE));
        // (データは `libsystem::PAGE` まで。各ライブラリの性質試験がこの大きさに収まることを確かめる)
        let end = data.saturating_add(len64(sake_mac_core::libsystem::PAGE));
        if self.layout.areas.overlaps(&(at..end)) {
            return Err(End::Unsupported(Unsupported::Linking(Linkage::Occupied)));
        }
        self.space.place(&(at..data), Prot::READ_EXECUTE, code)?.map_err(Abort::Limit)?;
        self.layout.areas.insert(Area { start: at, end: data, prot: Prot::READ_EXECUTE, kind: Kind::Object(0), locked: false, marks: Marks::default() });
        self.layout.areas.insert(Area { start: data, end, prot: Prot::READ_WRITE, kind: Kind::Object(0), locked: false, marks: Marks::default() });
        Ok(())
    }

    /// 失敗したアクセスを、できるなら許されるようにする。許されなければ終わらせるシグナル。
    ///
    /// # 契約
    /// - 前: `at` への `access` は今失敗した @caller
    /// - 拒む: kome の失敗と資源の上限なら `End`
    /// - 後: 内容を置いてやり直せるなら `None`、何も対応していなければ SIGSEGV、許されないか内容が無ければ SIGBUS @test(every_file_ends_as_on_macos)
    /// - 失敗: 変えうる self, files — 内容を置く途中で止まる @test(memory_out_of_resources_stops)
    #[flux_rs::spec(fn<S>(&mut Self, &mut Files<S>, u64, Access) -> Result<Option<Signal>, End>)]
    pub fn touch<S: Store>(&mut self, files: &mut Files<S>, at: u64, access: Access) -> Result<Option<Signal>, End> {
        if self.demand(files).touch(at, access)? {
            return Ok(None);
        }
        let taken = self.layout.areas.at_or_above(at).is_some_and(|area| area.start <= at);
        Ok(Some(if taken { Signal::Bus } else { Signal::Segmentation }))
    }

    /// ゲストの `at` から `out` の長さだけ読む。触れられない番地に当たれば、その前までの長さを返す。
    ///
    /// # 契約
    /// - 拒む: メモリの経路の障害か kome の失敗なら `Abort`
    /// - 後: 先頭から読めた長さ @test(memory_answers_as_macos_did)
    /// - 失敗: 変えうる out, self, files — 前の部分を読んだ後で止まる @test(memory_out_of_resources_stops)
    #[flux_rs::spec(fn<S>(&mut Self, &mut Files<S>, u64, &mut [u8]) -> Result<usize, Abort>)]
    pub fn copy_in<S: Store>(&mut self, files: &mut Files<S>, at: u64, out: &mut [u8]) -> Result<usize, Abort> {
        self.demand(files).copy_in(at, out)
    }

    /// ゲストの `at` から `data` を書く。触れられない番地に当たれば、その前までの長さを返す。
    ///
    /// # 契約
    /// - 拒む: メモリの経路の障害か kome の失敗なら `Abort`
    /// - 後: 先頭から書けた長さ @test(memory_answers_as_macos_did)
    /// - 失敗: 変えうる self, files — 前の部分を書いた後で止まる @test(memory_out_of_resources_stops)
    #[flux_rs::spec(fn<S>(&mut Self, &mut Files<S>, u64, &[u8]) -> Result<usize, Abort>)]
    pub fn copy_out<S: Store>(&mut self, files: &mut Files<S>, at: u64, data: &[u8]) -> Result<usize, Abort> {
        self.demand(files).copy_out(at, data)
    }
}

/// `data` を、後ろに 0 を足して `size` バイトまで伸ばす。
#[flux_rs::spec(fn(&mut Vec<u8>, usize) -> Result<(), Abort>)]
pub(crate) fn room(data: &mut Vec<u8>, size: usize) -> Result<(), Abort> {
    data.try_reserve(size.saturating_sub(data.len())).map_err(|_| Abort::Limit(kome::Resource::HostMemory))?;
    data.resize(size, 0);
    Ok(())
}

#[cfg(test)]
mod tests;
