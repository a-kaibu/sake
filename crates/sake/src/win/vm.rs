//! `VirtualAlloc` と `VirtualFree` の領域の規則。
//!
//! 領域は `VirtualAlloc` が予約した範囲で、先頭は確保の粒度 (64 KiB) に、長さはページに揃う。
//! 領域の中の各ページは、予約だけか、内容を持つ (確定した) かのどちらかである。どちらであるかは
//! kome のマッピング (予約だけのマッピングか、実体のあるマッピングか) が唯一の記録で、ここでは
//! 写しを持たない。

use kome::{MapSource, Prot};

use super::{Env, Windows, state};
use crate::end::{End, Unsupported, or_limit};
use crate::guest::{GRANULE, PAGE, Va, align_down, align_up};
use crate::win::USER_FIRST;
use crate::win::USER_LAST;
use crate::win::error::WinError;

/// MEM_COMMIT
pub const MEM_COMMIT: u32 = 0x1000;
/// MEM_RESERVE
pub const MEM_RESERVE: u32 = 0x2000;
/// MEM_DECOMMIT
pub const MEM_DECOMMIT: u32 = 0x4000;
/// MEM_RELEASE
pub const MEM_RELEASE: u32 = 0x8000;
/// MEM_RESET
pub const MEM_RESET: u32 = 0x8_0000;
/// MEM_TOP_DOWN
pub const MEM_TOP_DOWN: u32 = 0x10_0000;
/// MEM_WRITE_WATCH
pub const MEM_WRITE_WATCH: u32 = 0x20_0000;
/// MEM_PHYSICAL
pub const MEM_PHYSICAL: u32 = 0x40_0000;
/// MEM_RESET_UNDO
pub const MEM_RESET_UNDO: u32 = 0x100_0000;
/// MEM_LARGE_PAGES
pub const MEM_LARGE_PAGES: u32 = 0x2000_0000;

const API_ALLOC: &str = "VirtualAlloc";
const API_FREE: &str = "VirtualFree";

/// ページの保護の指定 (`PAGE_*`)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageProtect {
    /// PAGE_NOACCESS
    NoAccess,
    /// PAGE_READONLY
    ReadOnly,
    /// PAGE_READWRITE
    ReadWrite,
    /// PAGE_EXECUTE_READ
    ExecuteRead,
    /// PAGE_EXECUTE_READWRITE
    ExecuteReadWrite,
}

impl PageProtect {
    /// kome の権限。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: kome の権限 @test(sake::headless the_default_host_matches_windows)
    #[must_use]
    pub const fn prot(self) -> Prot {
        match self {
            PageProtect::NoAccess => Prot::NONE,
            PageProtect::ReadOnly => Prot::READ,
            PageProtect::ReadWrite => Prot::READ_WRITE,
            PageProtect::ExecuteRead => Prot::READ_EXECUTE,
            PageProtect::ExecuteReadWrite => Prot::READ_WRITE_EXECUTE,
        }
    }
}

/// 保護の指定を解釈した結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Protect {
    /// 扱える指定。
    Valid(PageProtect),
    /// Windows が `ERROR_INVALID_PARAMETER` で拒む指定。
    Invalid,
    /// 対応範囲に無い指定。
    Unsupported(&'static str),
}

/// `PAGE_*` の値を解釈する。
///
/// # 契約
/// - 前: なし
/// - 後: `PAGE_*` の値の解釈 (扱う五つは権限、修飾と書き込み時の写しと実行だけは扱わない、他は無効) @test(any_calls_keep_the_runtime_whole)
#[must_use]
pub const fn protect(value: u32) -> Protect {
    // 修飾 (PAGE_GUARD、PAGE_NOCACHE、PAGE_WRITECOMBINE) は扱わない。
    if value & 0x700 != 0 {
        return Protect::Unsupported("PAGE_GUARD、PAGE_NOCACHE、PAGE_WRITECOMBINE");
    }
    match value {
        0x01 => Protect::Valid(PageProtect::NoAccess),
        0x02 => Protect::Valid(PageProtect::ReadOnly),
        0x04 => Protect::Valid(PageProtect::ReadWrite),
        0x20 => Protect::Valid(PageProtect::ExecuteRead),
        0x40 => Protect::Valid(PageProtect::ExecuteReadWrite),
        0x08 | 0x80 => Protect::Unsupported("PAGE_WRITECOPY、PAGE_EXECUTE_WRITECOPY"),
        0x10 => Protect::Unsupported("PAGE_EXECUTE"),
        _ => Protect::Invalid,
    }
}

/// `VirtualAlloc` の確保の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AllocKind {
    /// 予約だけ。
    Reserve,
    /// 予約済みの範囲を確定する。アドレスが NULL なら、予約して確定する。
    Commit,
    /// 予約して確定する。
    ReserveCommit,
}

/// 確保の種類の解釈。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// 扱える指定。
    Valid(AllocKind),
    /// Windows が `ERROR_INVALID_PARAMETER` で拒む指定。
    Invalid,
    /// 対応範囲に無い指定。
    Unsupported(&'static str),
}

/// `MEM_*` の値を解釈する。
///
/// # 契約
/// - 前: なし
/// - 後: `MEM_*` の値の解釈 (予約、確定、両方は扱う、特別な指定は扱わない、他は無効) @test(any_calls_keep_the_runtime_whole)
#[must_use]
pub const fn alloc_kind(value: u32) -> Kind {
    let special = MEM_RESET | MEM_RESET_UNDO | MEM_TOP_DOWN | MEM_WRITE_WATCH | MEM_PHYSICAL | MEM_LARGE_PAGES;
    if value & special != 0 && value & !(special | MEM_COMMIT | MEM_RESERVE) == 0 {
        return Kind::Unsupported("MEM_RESET、MEM_TOP_DOWN、MEM_WRITE_WATCH、MEM_PHYSICAL、MEM_LARGE_PAGES");
    }
    match value {
        MEM_RESERVE => Kind::Valid(AllocKind::Reserve),
        MEM_COMMIT => Kind::Valid(AllocKind::Commit),
        0x3000 => Kind::Valid(AllocKind::ReserveCommit),
        _ => Kind::Invalid,
    }
}

/// ページを並べた範囲。先頭と終わりはページに揃う。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Pages {
    first: u32,
    /// 終わりの次のアドレス。`first` より大きい。
    end: u32,
}

impl Pages {
    /// `addr` から `size` バイトにかかるページ。アドレス空間を越えるなら `None`。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: アドレス空間を越えるなら `None`
    /// - 後: `addr` から `size` バイトにかかるページ
    fn covering(addr: u32, size: u32) -> Option<Pages> {
        let first = align_down(addr, PAGE);
        let end = align_up(addr.checked_add(size)?, PAGE)?;
        (end > first).then_some(Pages { first, end })
    }

    /// # 契約
    /// - 前: なし
    /// - 後: ページの並びのバイト数
    fn len(self) -> u32 {
        self.end.wrapping_sub(self.first)
    }

    /// # 契約
    /// - 前: なし
    /// - 後: ページの並びが `base` から `len` バイトの中にあるか
    fn within(self, base: u32, len: u32) -> bool {
        base <= self.first && base.checked_add(len).is_some_and(|end| self.end <= end)
    }
}

impl Windows {
    /// `addr` を含む領域の先頭と長さ。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: どの領域にも入らなければ `None`
    /// - 後: `addr` を含む領域の先頭と長さ
    fn region_of(&self, addr: u32) -> Option<(u32, u32)> {
        let (&base, &len) = self.regions.range(..=addr).next_back()?;
        (addr.wrapping_sub(base) < len).then_some((base, len))
    }

    /// `pages` の中の、確定したページと予約だけのページの並び。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 領域の中に穴がある、またはマッピングが 32 ビットに収まらなければ `End`
    /// - 後: `pages` の中の、確定したページ (その権限) と予約だけのページの並び
    /// - 失敗: 何も変えない
    fn runs(&self, env: &Env<'_>, pages: Pages) -> Result<Vec<(Pages, Option<Prot>)>, End> {
        let mut runs = Vec::new();
        let mut at = pages.first;
        while at < pages.end {
            let mapping = env.kernel.mapping_at(self.process, Va::new(at).kome())?.ok_or(state("領域の中に穴がある"))?;
            let last = u32::try_from(mapping.range().last().get()).map_err(|_| state("32 ビットに収まらないマッピング"))?;
            let end = last.saturating_add(1).min(pages.end);
            let committed = match mapping.source() {
                MapSource::Reserved => None,
                MapSource::Backing { .. } => Some(mapping.prot()),
            };
            runs.push((Pages { first: at, end }, committed));
            at = end;
        }
        Ok(runs)
    }

    /// `pages` を確定し、`prot` にする。確定済みのページは内容を保ったまま権限だけ変える。
    /// 失敗したとき (資源の上限) は、このときに確定したページを予約へ戻す。
    ///
    /// # 契約
    /// - 前: `pages` は予約した領域の中 @caller
    /// - 拒む: 並びを読めない、または戻せなければ `End`。資源が足りなければ、このときに確定したページを予約へ戻して `Ok(Err(資源))`
    /// - 後: `pages` を確定して `prot` にする。確定済みのページは内容を保ったまま権限だけ変える
    /// - 変える: env
    /// - 失敗: 変えうる env — 確定したページを戻す途中で止まる
    fn commit_pages(&mut self, env: &mut Env<'_>, pages: Pages, prot: Prot) -> Result<Result<(), kome::Resource>, End> {
        let runs = self.runs(env, pages)?;
        let mut done: Vec<Pages> = Vec::new();
        for (run, committed) in runs {
            let range = Va::new(run.first).range(u64::from(run.len())).ok_or(state("長さ 0 の並び"))?;
            let outcome = match committed {
                Some(current) if current == prot => Ok(()),
                Some(_) => or_limit(env.backings.protect(env.kernel, self.process, range, prot))?.map(|_| ()),
                None => {
                    env.backings.unmap(env.kernel, self.process, range)?;
                    match env.commit(self.process, Va::new(run.first), run.len(), prot)? {
                        Ok(()) => {
                            done.push(run);
                            Ok(())
                        }
                        Err(resource) => {
                            env.reserve(self.process, Va::new(run.first), u64::from(run.len()))?.map_err(End::Limit)?;
                            Err(resource)
                        }
                    }
                }
            };
            if let Err(resource) = outcome {
                for undo in done {
                    self.decommit_run(env, undo)?;
                }
                return Ok(Err(resource));
            }
        }
        Ok(Ok(()))
    }

    /// 確定したページを予約だけへ戻す。
    ///
    /// # 契約
    /// - 前: `run` は確定したページの並び @caller
    /// - 拒む: 外せない、または予約へ戻せなければ `End`
    /// - 後: 確定したページを予約だけへ戻す
    /// - 変える: env
    /// - 失敗: 変えうる env — 外した後で予約へ戻せずに止まる
    fn decommit_run(&self, env: &mut Env<'_>, run: Pages) -> Result<(), End> {
        let range = Va::new(run.first).range(u64::from(run.len())).ok_or(state("長さ 0 の並び"))?;
        env.backings.unmap(env.kernel, self.process, range)?;
        // 外した直後の同じ範囲なので、マッピングの数は増えない。
        env.reserve(self.process, Va::new(run.first), u64::from(run.len()))?.map_err(End::Limit)
    }

    /// `VirtualAlloc`。成功すれば領域の中のアドレスを、失敗すれば `Err(エラー)` を返す。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 扱わない種類か権限か範囲なら `End`
    /// - 後: 無効な種類・権限・大きさは INVALID_PARAMETER。新しい領域なら予約して (求めれば確定して) その先頭。予約した領域の中の確定ならそのページを確定してその先頭。範囲が違えば INVALID_ADDRESS、資源が足りなければ NOT_ENOUGH_MEMORY @test(sake::headless the_default_host_matches_windows)
    /// - 変える: env, self.regions
    /// - 失敗: 変えうる env, self.regions — 予約した後や確定を戻す途中で止まる @test(any_calls_keep_the_runtime_whole)
    pub fn virtual_alloc(
        &mut self,
        env: &mut Env<'_>,
        addr: u32,
        size: u32,
        kind: u32,
        protect_value: u32,
    ) -> Result<Result<u32, WinError>, End> {
        let unsupported = |case| End::Unsupported(Unsupported::Api { api: API_ALLOC, case });
        let kind = match alloc_kind(kind) {
            Kind::Valid(kind) => kind,
            Kind::Invalid => return Ok(Err(WinError::INVALID_PARAMETER)),
            Kind::Unsupported(case) => return Err(unsupported(case)),
        };
        let prot = match protect(protect_value) {
            Protect::Valid(prot) => prot.prot(),
            Protect::Invalid => return Ok(Err(WinError::INVALID_PARAMETER)),
            Protect::Unsupported(case) => return Err(unsupported(case)),
        };
        if size == 0 {
            return Ok(Err(WinError::INVALID_PARAMETER));
        }
        match (kind, addr) {
            (AllocKind::Commit, 0) | (AllocKind::Reserve | AllocKind::ReserveCommit, _) => {
                self.reserve_region(env, addr, size, prot, kind != AllocKind::Reserve)
            }
            (AllocKind::Commit, _) => {
                let Some(pages) = Pages::covering(addr, size) else { return Ok(Err(WinError::INVALID_ADDRESS)) };
                let Some((base, len)) = self.region_of(pages.first) else { return Ok(Err(WinError::INVALID_ADDRESS)) };
                if !pages.within(base, len) {
                    return Ok(Err(WinError::INVALID_ADDRESS));
                }
                Ok(match self.commit_pages(env, pages, prot)? {
                    Ok(()) => Ok(pages.first),
                    Err(_) => Err(WinError::NOT_ENOUGH_MEMORY),
                })
            }
        }
    }

    /// 新しい領域を予約する。`commit` なら全体を確定する。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 利用者の範囲の外のアドレス、または予約や確定を戻せなければ `End`
    /// - 後: アドレスが 0 なら空きに、そうでなければ粒度の境から予約して覚え、`commit` なら全体を確定する。空きが無い・資源が足りなければ NOT_ENOUGH_MEMORY (予約も戻す)、重なれば INVALID_ADDRESS
    /// - 変える: env, self.regions
    /// - 失敗: 変えうる env, self.regions — 予約した後で止まる
    fn reserve_region(&mut self, env: &mut Env<'_>, addr: u32, size: u32, prot: Prot, commit: bool) -> Result<Result<u32, WinError>, End> {
        let (base, len) = if addr == 0 {
            let Some(len) = align_up(size, PAGE) else { return Ok(Err(WinError::NOT_ENOUGH_MEMORY)) };
            match self.find_user(env, len)? {
                Some(base) => (base.get(), len),
                None => return Ok(Err(WinError::NOT_ENOUGH_MEMORY)),
            }
        } else {
            let base = align_down(addr, GRANULE);
            let Some(end) = addr.checked_add(size).and_then(|end| align_up(end, PAGE)) else {
                return Ok(Err(WinError::INVALID_ADDRESS));
            };
            if base < USER_FIRST || end.wrapping_sub(1) > USER_LAST {
                return Err(End::Unsupported(Unsupported::Api { api: API_ALLOC, case: "利用者の範囲の外のアドレス" }));
            }
            let len = end.wrapping_sub(base);
            let range = Va::new(base).range(u64::from(len)).ok_or(state("長さ 0 の領域"))?;
            let occupied = env
                .kernel
                .next_mapping(self.process, range.start())?
                .is_some_and(|mapping| mapping.range().overlaps(range));
            if occupied {
                return Ok(Err(WinError::INVALID_ADDRESS));
            }
            (base, len)
        };
        if env.reserve(self.process, Va::new(base), u64::from(len))?.is_err() {
            return Ok(Err(WinError::NOT_ENOUGH_MEMORY));
        }
        self.regions.insert(base, len);
        if commit && self.commit_pages(env, Pages { first: base, end: base.wrapping_add(len) }, prot)?.is_err() {
            self.regions.remove(&base);
            self.unmap(env, Va::new(base), len)?;
            return Ok(Err(WinError::NOT_ENOUGH_MEMORY));
        }
        Ok(Ok(base))
    }

    /// `VirtualFree`。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 領域の途中からの長さ 0 の MEM_DECOMMIT、または外せなければ `End`
    /// - 後: MEM_RELEASE は領域の先頭で長さ 0 なら領域を全て外す。MEM_DECOMMIT は領域の中の確定したページを予約へ戻す。違えば INVALID_PARAMETER か INVALID_ADDRESS @test(sake::headless the_default_host_matches_windows)
    /// - 変える: env, self.regions
    /// - 失敗: 変えうる env, self.regions — 覚えを消した後や戻す途中で止まる @test(any_calls_keep_the_runtime_whole)
    pub fn virtual_free(&mut self, env: &mut Env<'_>, addr: u32, size: u32, kind: u32) -> Result<Result<(), WinError>, End> {
        match kind {
            MEM_RELEASE => {
                if size != 0 {
                    return Ok(Err(WinError::INVALID_PARAMETER));
                }
                let Some(len) = self.regions.get(&addr).copied() else { return Ok(Err(WinError::INVALID_ADDRESS)) };
                self.regions.remove(&addr);
                self.unmap(env, Va::new(addr), len)?;
                Ok(Ok(()))
            }
            MEM_DECOMMIT => {
                let Some((base, len)) = self.region_of(addr) else { return Ok(Err(WinError::INVALID_ADDRESS)) };
                let pages = if size == 0 {
                    if addr != base {
                        return Err(End::Unsupported(Unsupported::Api {
                            api: API_FREE,
                            case: "領域の途中からの長さ 0 の MEM_DECOMMIT",
                        }));
                    }
                    Pages { first: base, end: base.wrapping_add(len) }
                } else {
                    match Pages::covering(addr, size) {
                        Some(pages) if pages.within(base, len) => pages,
                        Some(_) | None => return Ok(Err(WinError::INVALID_ADDRESS)),
                    }
                };
                for (run, committed) in self.runs(env, pages)? {
                    if committed.is_some() {
                        self.decommit_run(env, run)?;
                    }
                }
                Ok(Ok(()))
            }
            _ => Ok(Err(WinError::INVALID_PARAMETER)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_protect_value_has_one_meaning() {
        let valid = [(0x01, PageProtect::NoAccess), (0x02, PageProtect::ReadOnly), (0x04, PageProtect::ReadWrite), (0x20, PageProtect::ExecuteRead), (0x40, PageProtect::ExecuteReadWrite)];
        for value in 0..0x800u32 {
            let expected = valid.iter().find(|(raw, _)| *raw == value).map(|(_, prot)| *prot);
            match protect(value) {
                Protect::Valid(prot) => assert_eq!(Some(prot), expected, "{value:#x}"),
                Protect::Invalid => assert!(expected.is_none() && value & 0x700 == 0 && ![0x08, 0x10, 0x80].contains(&value), "{value:#x}"),
                Protect::Unsupported(_) => assert!(expected.is_none(), "{value:#x}"),
            }
        }
    }

    #[test]
    fn alloc_kinds_accept_only_reserve_and_commit() {
        assert_eq!(alloc_kind(MEM_RESERVE), Kind::Valid(AllocKind::Reserve));
        assert_eq!(alloc_kind(MEM_COMMIT), Kind::Valid(AllocKind::Commit));
        assert_eq!(alloc_kind(MEM_COMMIT | MEM_RESERVE), Kind::Valid(AllocKind::ReserveCommit));
        assert_eq!(alloc_kind(0), Kind::Invalid);
        assert_eq!(alloc_kind(MEM_RELEASE), Kind::Invalid);
        assert!(matches!(alloc_kind(MEM_RESERVE | MEM_TOP_DOWN), Kind::Unsupported(_)));
    }

    #[test]
    fn pages_cover_partial_pages_on_both_ends() {
        assert_eq!(Pages::covering(0x1_0FFF, 2), Some(Pages { first: 0x1_0000, end: 0x1_2000 }));
        assert_eq!(Pages::covering(0xFFFF_F000, 0x1000), None);
        assert!(Pages { first: 0x1_0000, end: 0x1_2000 }.within(0x1_0000, 0x2000));
        assert!(!Pages { first: 0x1_0000, end: 0x1_3000 }.within(0x1_0000, 0x2000));
    }
}
