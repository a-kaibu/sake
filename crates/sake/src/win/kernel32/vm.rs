//! `VirtualAlloc`・`VirtualFree`・`VirtualQuery` の領域の規則と、利用者の範囲の確保の記録。
//!
//! 利用者の範囲に置くもの (VirtualAlloc の領域、イメージ、スタック、ヒープ、環境の写しなど) は全て
//! ここの [`Windows::allocate`] か `reserve_region` か [`Windows::record_image`] を通り、確保の先頭・
//! 長さ・確保の時の権限・出どころを `allocations` に記録する。`VirtualQuery` はこの記録とマッピングから
//! 答える。kome のマッピングを直に置く・外す `Env` の口は [`Recording`] を求め、それを作れるのはこの
//! モジュールだけなので、他の所は記録せずに範囲を取れない (システムの範囲のページもここが取る)。
//!
//! 領域は `VirtualAlloc` が予約した範囲で、先頭は確保の粒度 (64 KiB) に、長さはページに揃う。
//! 領域の中の各ページは、予約だけか、内容を持つ (確定した) かのどちらかである。どちらであるかは
//! kome のマッピング (予約だけのマッピングか、実体のあるマッピングか) が唯一の記録で、ここでは
//! 写しを持たない。

use crate::win::args::{DataLength, Number, Protection as Wanted};
use kome::{BackingOffset, GuestRange, MapSource, PageSize, Prot, ProcessId, ProcessPhase, Resource};
use sake_kernel32_core::memory::alloc::{AllocKind, Kind, alloc_kind};
use sake_kernel32_core::memory::regions::{self, Region};
use sake_kernel32_core::memory::space::calls::Asked;
use sake_kernel32_core::memory::space::take::{Reserving, Taken};
use sake_kernel32_core::memory::space::{Mapped, Mapper, Vm};
use sake_winapi::step::Halt;
use sake_winapi::guest::Memory;
use sake_geom::Span;
use sake_kernel32_core::memory::pages::Pages;

use crate::end::{Broken, End, Unsupported, or_limit};
use crate::guest::{PAGE, PageLen, Va, align_up};
use crate::load::Placed;
use crate::pe::{Image, Import, Width};
use crate::win::error::WinError;
use sake_kernel32_core::memory::counters::{Shrink, Usage};
use crate::win::{Env, GATE_FIRST, GATE_LAST, GATE_SLOT, SHARED_FIRST, USER_FIRST, Windows, state};

pub use sake_kernel32_core::boundary::USER_LIMIT;
pub use sake_kernel32_core::memory::alloc::{MEM_COMMIT, MEM_LARGE_PAGES, MEM_PHYSICAL, MEM_RESERVE, MEM_RESET, MEM_RESET_UNDO, MEM_TOP_DOWN, MEM_WRITE_WATCH};
pub use sake_kernel32_core::memory::protect::{PageProtect, Protect, Protection, protect};
pub use sake_kernel32_core::memory::space::calls::{MEM_DECOMMIT, MEM_RELEASE};
pub use sake_kernel32_core::memory::space::query::{BasicInfo, Look, MEM_FREE};
pub use sake_kernel32_core::memory::space::{Allocation, MEM_IMAGE, MEM_MAPPED, MEM_PRIVATE, Origin, View};

/// `PAGE_EXECUTE_WRITECOPY` (イメージの確保の時の権限)。
const PAGE_EXECUTE_WRITECOPY: u32 = 0x80;

const API_ALLOC: &str = "VirtualAlloc";
const API_FREE: &str = "VirtualFree";
const API_PROTECT: &str = "VirtualProtect";
const API_QUERY: &str = "VirtualQuery";

/// 範囲を記録する所 (このモジュール) の証。kome のマッピングを直に置く・外す `Env` の口 (`commit`・
/// `reserve`・`map`・`unmap`) はこれを求める。欄が非公開なので、作れるのはこのモジュールだけ。
pub(crate) struct Recording(());

/// このモジュールが `Env` の口へ渡す証。
const RECORDING: Recording = Recording(());

/// 利用者が使えない範囲 (0 から利用者の範囲の前までと、共有のページから上) を、内容の無い予約で塞ぐ。
///
/// # 契約
/// - 拒む: 資源が尽きるか kome の失敗なら `End`
/// - 後: 二つの範囲を内容の無い予約にする @test(sake::guests vquery::the_default_host_matches_windows)
/// - 失敗: 変えうる env — 塞ぐ途中で止まる (後片付けは実行統括がプロセスごと行う)
pub(in crate::win) fn block_unusable(env: &mut Env<'_>, process: ProcessId) -> Result<(), End> {
    let blocked = [
        (0, u64::from(USER_FIRST)),
        (SHARED_FIRST, regions::above(SHARED_FIRST)),
    ];
    for (first, len) in blocked {
        env.reserve(&RECORDING, process, Va::new(first), len)?.map_err(End::Limit)?;
    }
    Ok(())
}

/// 表の関数の入口 (枠) ごとの、ゲストが読むバイト: 他の関数へ移すだけの kernel32 の関数の入口と同じ
/// `mov edi,edi`・`push ebp`・`mov ebp,esp`・`pop ebp`・`jmp [番地]` と 4 つの `int3` (Windows 実機 guest/apistub.golden)。
/// 番地は読める [`GATE_FIRST`]。ゲストがここへ来ると実行統括が表の関数を呼ぶので、このバイトは実行しない。
///
/// 椎名里緒 (体験版 0b71) は入口の 8 バイトにブレークポイント (0xCC) が無いことを確かめる。
const GATE_CODE: [u8; 16] = {
    let [a, b, c, d] = GATE_FIRST.to_le_bytes();
    [0x8B, 0xFF, 0x55, 0x8B, 0xEC, 0x5D, 0xFF, 0x25, a, b, c, d, 0xCC, 0xCC, 0xCC, 0xCC]
};
const _: () = assert!(GATE_SLOT == 16, "入口のバイトは枠の大きさ");

/// 境界の入口の番地か。
///
/// # 契約
/// - 後: GATE_FIRST から GATE_LAST までなら真 @test(the_entries_are_found_at_both_ends)
pub(in crate::win) fn is_gate(addr: kome::GuestAddr) -> bool {
    let first = u64::from(GATE_FIRST);
    let last = u64::from(GATE_LAST);
    first <= addr.get() && addr.get() <= last
}

/// `addr` を含む境界の入口のページに、読んで実行できる [`GATE_CODE`] を置く。入口のバイトを読むゲストは少ないので、
/// 初めて触れたページだけを置く ([`Env::repair`])。
///
/// # 契約
/// - 前: `addr` は境界の入口の範囲で、そのページはまだ置いていない @caller
/// - 拒む: 資源が尽きるか kome の失敗なら `End`
/// - 後: そのページは読んで実行できる、枠ごとの [`GATE_CODE`] @test(sake::guests apistub::the_default_host_matches_windows)
/// - 失敗: 変えうる env — 置く途中で止まる (後片付けは実行統括がプロセスごと行う)
pub(in crate::win) fn place_gate(env: &mut Env<'_>, process: ProcessId, addr: kome::GuestAddr) -> Result<(), End> {
    let len = u64::from(PAGE);
    let contents: Vec<u8> = GATE_CODE.iter().copied().cycle().take(crate::guest::host_len(PAGE)).collect();
    let backing = or_limit(env.kernel.create_backing(process, len))?.map_err(End::Limit)?;
    if !matches!(env.fill(backing, len, &contents), Ok(true)) {
        env.kernel.release_backing(process, backing)?;
        return Err(End::Limit(Resource::HostMemory));
    }
    let page = kome::GuestAddr::new(regions::page_of(addr.get()));
    let range = GuestRange::new(page, len).ok_or(state("境界の入口のページの範囲"))?;
    or_limit(env.map(&RECORDING, process, range, MapSource::Backing { backing, offset: BackingOffset::new(0) }, Prot::READ_EXECUTE))?.map_err(End::Limit)?;
    env.kernel.release_backing(process, backing)?;
    Ok(())
}

/// kome のマッピングを置く・外す口。返した量はプロセスのメモリの量の覚えに数える。
pub(in crate::win) struct Maps<'a, 'e> {
    env: &'a mut Env<'e>,
    process: ProcessId,
    usage: &'a mut Usage,
}

fn halted(end: End) -> Halt {
    match end {
        End::Limit(resource) => Halt::Exhausted(resource),
        End::Broken(broken) => Halt::Broken(broken),
        End::Exited { .. } | End::Unsupported(_) | End::BadImage(_) | End::Hung | End::StepLimit | End::Halted | End::Cancelled | End::Host(_) => {
            Halt::Broken(Broken::State("仮想メモリの操作が、障害でも上限でもない訳で終わった"))
        }
    }
}

/// ゲストのメモリに触れない処理の失敗を、`api` の実行の終わりにする。
pub(in crate::win) const fn ended(api: &'static str, halt: Halt) -> End {
    match halt {
        Halt::Fault(_) => End::Broken(Broken::State("ゲストのメモリに触れない処理がメモリの障害を返した")),
        Halt::Refused(case) => End::Unsupported(Unsupported::Api { api, case }),
        Halt::Exhausted(resource) => End::Limit(resource),
        Halt::Broken(broken) => End::Broken(broken),
    }
}

fn narrow(addr: kome::GuestAddr) -> Result<u32, Halt> {
    u32::try_from(addr.get()).map_err(|_| Halt::Broken(Broken::State("32 ビットに収まらないマッピング")))
}

fn range_of(region: Region) -> Result<GuestRange, Halt> {
    Va::new(region.base).range(u64::from(region.len)).ok_or(Halt::Broken(Broken::State("長さ 0 の範囲")))
}

impl<'a, 'e> Maps<'a, 'e> {
    pub(in crate::win) const fn new(env: &'a mut Env<'e>, process: ProcessId, usage: &'a mut Usage) -> Self {
        Self { env, process, usage }
    }
}

impl Memory for Maps<'_, '_> {
    fn load(&mut self, process: ProcessId, at: Va, into: &mut [u8]) -> Result<(), Halt> {
        Memory::load(self.env, process, at, into)
    }

    fn store(&mut self, process: ProcessId, at: Va, bytes: &[u8]) -> Result<(), Halt> {
        Memory::store(self.env, process, at, bytes)
    }

    fn writable(&mut self, process: ProcessId, at: Va, len: usize) -> Result<(), Halt> {
        Memory::writable(self.env, process, at, len)
    }
}

impl Mapper for Maps<'_, '_> {
    fn find_free(&mut self, len: u32, align: u32, within: Region) -> Result<Option<u32>, Halt> {
        let align = PageSize::new(u64::from(align)).ok_or(Halt::Broken(Broken::State("確保の境")))?;
        self.env.kernel.find_free(self.process, u64::from(len), align, range_of(within)?)?.map(narrow).transpose()
    }

    fn next(&mut self, at: u32) -> Result<Option<Mapped>, Halt> {
        let Some(mapping) = self.env.kernel.next_mapping(self.process, Va::new(at).kome())? else { return Ok(None) };
        let backed = matches!(mapping.source(), MapSource::Backing { .. });
        Ok(Some(Mapped { first: narrow(mapping.range().start())?, last: narrow(mapping.range().last())?, prot: mapping.prot(), backed }))
    }

    fn reserve(&mut self, region: Region) -> Result<Result<(), Resource>, Halt> {
        self.env.reserve(&RECORDING, self.process, Va::new(region.base), u64::from(region.len)).map_err(halted)
    }

    fn commit(&mut self, region: Region, prot: Prot) -> Result<Result<(), Resource>, Halt> {
        self.env.commit(&RECORDING, self.process, Va::new(region.base), region.len, prot).map_err(halted)
    }

    fn unmap(&mut self, region: Region) -> Result<(), Halt> {
        self.env.unmap(&RECORDING, self.process, range_of(region)?)?;
        Ok(())
    }

    fn give_back(&mut self, region: Region) -> Result<(), Halt> {
        if self.env.kernel.process_phase(self.process) != Ok(ProcessPhase::Alive) {
            return Ok(());
        }
        let before = self.env.kernel.mapped_bytes(self.process)?;
        Mapper::unmap(self, region)?;
        let after = self.env.kernel.mapped_bytes(self.process)?;
        self.usage.note(Shrink { before, after });
        Ok(())
    }

    fn protect(&mut self, region: Region, prot: Prot) -> Result<Result<(), Resource>, Halt> {
        Ok(or_limit(self.env.protect(self.process, range_of(region)?, prot)).map_err(halted)?.map(|_| ()))
    }

    fn unwritten(&mut self, at: u32, end: u32) -> (bool, u32) {
        self.env.copies().unwritten_run(self.process, &(at..end))
    }
}

impl Windows {
    /// このプロセスの仮想メモリの覚えと kome の口を借りて `act` を行う。失敗は `api` の終わりにする。
    pub(in crate::win) fn with_vm<T>(&mut self, env: &mut Env<'_>, api: &'static str, act: impl FnOnce(&mut Vm<'_>) -> Result<T, Halt>) -> Result<T, End> {
        let kernel32 = &mut self.own.kernel32;
        let mut maps = Maps { env, process: self.core.process, usage: &mut kernel32.usage };
        act(&mut Vm { space: &mut kernel32.space, mapper: &mut maps }).map_err(|halt| ended(api, halt))
    }

    pub(in crate::win) fn allocated_bytes(&self) -> u32 {
        self.own.kernel32.space.bytes()
    }

    pub(in crate::win) fn image_at(&self, addr: u32) -> Option<u32> {
        self.own.kernel32.space.at(addr).and_then(|(base, allocation)| matches!(allocation.origin, Origin::Image).then_some(base))
    }

    fn taken(&mut self, env: &mut Env<'_>, act: impl FnOnce(&mut Vm<'_>) -> Result<Taken, Halt>) -> Result<Result<Va, Resource>, End> {
        Ok(self.with_vm(env, API_ALLOC, act)?.map(Va::new))
    }

    /// `len` バイトを読み書きで確定して確保する。
    ///
    /// # Errors
    /// kome の失敗か、測っていない使い方。
    pub fn allocate(&mut self, env: &mut Env<'_>, len: PageLen, origin: Origin) -> Result<Result<Va, Resource>, End> {
        self.taken(env, |vm| vm.allocate(len.get(), origin))
    }

    pub(in crate::win) fn allocate_as(&mut self, env: &mut Env<'_>, len: PageLen, origin: Origin, protect: PageProtect) -> Result<Result<Va, Resource>, End> {
        self.taken(env, |vm| vm.allocate_as(len.get(), origin, protect))
    }

    pub(in crate::win) fn place_table_header(&mut self, env: &mut Env<'_>) -> Result<Result<Va, Resource>, End> {
        self.with_vm(env, API_ALLOC, |vm| Ok(vm.table_header()?.map(Va::new)))
    }

    pub(in crate::win) fn reserve_committing(&mut self, env: &mut Env<'_>, len: u32, commit: u32, origin: Origin) -> Result<Result<Va, Resource>, End> {
        self.taken(env, |vm| vm.reserve_committing(Reserving { len, commit }, origin))
    }

    /// 先頭が `base` の確保を外す。
    ///
    /// # Errors
    /// kome の失敗か、測っていない使い方。
    pub fn release(&mut self, env: &mut Env<'_>, base: Va) -> Result<(), End> {
        self.with_vm(env, API_FREE, |vm| vm.release(base.get()))
    }

    pub(in crate::win) fn system_page(&mut self, env: &mut Env<'_>) -> Result<Result<Va, Resource>, End> {
        self.system_block(env, PAGE)
    }

    pub(in crate::win) fn system_block(&mut self, env: &mut Env<'_>, len: u32) -> Result<Result<Va, Resource>, End> {
        self.taken(env, |vm| vm.system_block(len))
    }

    pub(in crate::win) fn release_system_page(&mut self, env: &mut Env<'_>, base: Va) -> Result<(), End> {
        self.with_vm(env, API_FREE, |vm| vm.release_system_page(base.get()))
    }

    pub(in crate::win) fn place_image<A: Width>(&mut self, env: &mut Env<'_>, image: Image<A>, bind: fn(&mut Windows, &Import) -> Result<u32, End>) -> Result<Placed, End> {
        let size = image.size();
        let process = self.core.process;
        let placed = crate::load::place(env, &RECORDING, process, image, |import| bind(self, import))?;
        self.record_image(&placed, size)?;
        Ok(placed)
    }

    fn record_image(&mut self, placed: &Placed, len: u32) -> Result<(), End> {
        let len = align_up(len, sake_mem::guest::To(PAGE)).filter(|len| *len != 0).ok_or(state("長さ 0 のイメージ"))?;
        self.own.kernel32.space.allocations.insert(placed.base.get(), Allocation { len, protect: PAGE_EXECUTE_WRITECOPY, origin: Origin::Image });
        self.core.patched_pages.extend(placed.patched.iter().copied());
        Ok(())
    }

    /// 番地の `MEMORY_BASIC_INFORMATION`。
    ///
    /// # Errors
    /// kome の失敗か、測っていない使い方。
    pub fn virtual_query(&mut self, env: &mut Env<'_>, addr: u32) -> Result<Result<BasicInfo, WinError>, End> {
        let kernel32 = &mut self.own.kernel32;
        let mut maps = Maps { env, process: self.core.process, usage: &mut kernel32.usage };
        Vm { space: &mut kernel32.space, mapper: &mut maps }.virtual_query(addr, &self.core.patched_pages).map_err(|halt| ended(API_QUERY, halt))
    }

    pub(in crate::win) fn look(&mut self, env: &mut Env<'_>, addr: u32) -> Result<Look, End> {
        self.with_vm(env, API_QUERY, |vm| vm.look(addr))
    }

    pub(in crate::win) fn readable(&mut self, env: &mut Env<'_>, addr: u32, size: u32) -> Result<bool, End> {
        self.with_vm(env, API_QUERY, |vm| vm.readable(Span { start: addr, len: size }))
    }

    pub(in crate::win) fn lock_pages(&mut self, addr: u32, size: u32) -> bool {
        Pages::covering(Span { start: addr, len: size }).is_some_and(|pages| self.own.kernel32.space.marks.lock(pages))
    }

    pub(in crate::win) fn unlock_pages(&mut self, addr: u32, size: u32) -> bool {
        Pages::covering(Span { start: addr, len: size }).is_some_and(|pages| self.own.kernel32.space.marks.unlock(pages))
    }

    /// `VirtualAlloc`。写像の見え方の中の確定は見え方の側で行う。
    ///
    /// # Errors
    /// kome の失敗か、測っていない使い方。
    pub fn virtual_alloc(&mut self, env: &mut Env<'_>, addr: Va, size: DataLength, kind: Number, protect_value: Wanted) -> Result<Result<u32, WinError>, End> {
        let asked = Asked { addr: addr.get(), size: size.0, kind: kind.0, protect: protect_value.0 };
        if let Kind::Valid(AllocKind::Commit, _) = alloc_kind(asked.kind)
            && asked.addr != 0
            && let Some(found) = self.view_at(asked.addr)
        {
            return self.commit_view(env, found, asked.addr, asked.size, asked.protect);
        }
        self.with_vm(env, API_ALLOC, |vm| vm.virtual_alloc(asked))
    }

    /// `VirtualProtect`。前の権限を返し、断る時は前の権限に書く値を添える。
    ///
    /// # Errors
    /// kome の失敗か、測っていない使い方。
    pub fn virtual_protect(&mut self, env: &mut Env<'_>, addr: Va, size: DataLength, protect_value: Wanted) -> Result<Result<u32, (WinError, u32)>, End> {
        let (addr, size, value) = (addr.get(), size.0, protect_value.0);
        if let Some(found) = self.view_at(addr) {
            return self.protect_view(env, found, addr, size, value);
        }
        self.with_vm(env, API_PROTECT, |vm| vm.virtual_protect(Span { start: addr, len: size }, value))
    }

    /// `VirtualFree`。
    ///
    /// # Errors
    /// kome の失敗か、測っていない使い方。
    pub fn virtual_free(&mut self, env: &mut Env<'_>, addr: Va, size: DataLength, kind: Number) -> Result<Result<(), WinError>, End> {
        let (addr, size, kind) = (addr.get(), size.0, kind.0);
        if kind == MEM_RELEASE
            && size == 0
            && let Some(view) = self.own.kernel32.space.allocations.get(&addr).and_then(|allocation| allocation.mapped_view())
        {
            return Ok(Err(self.free_view(addr, view, addr, true)?));
        }
        if kind == MEM_DECOMMIT
            && let Some((base, _, view)) = self.view_at(addr)
        {
            return Ok(Err(self.free_view(base, view, addr, false)?));
        }
        self.with_vm(env, API_FREE, |vm| vm.virtual_free(Span { start: addr, len: size }, kind))
    }
}

mod view;

#[cfg(test)]
mod tests {
    use crate::win::{GATE_FIRST, GATE_LAST, USER_LAST};

    /// 入口の範囲は両端を含み、隣の番地は含まない。
    #[test]
    fn the_entries_are_found_at_both_ends() {
        let at = |addr: u32| super::is_gate(kome::GuestAddr::new(u64::from(addr)));
        assert_eq!([at(GATE_FIRST), at(GATE_LAST)], [true, true]);
        assert_eq!([at(USER_LAST), at(GATE_LAST + 1)], [false, false]);
    }
}
