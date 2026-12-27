//! `VirtualAlloc`・`VirtualProtect` に渡る `PAGE_*` の値の解釈と、kome の権限との行き来。

use kome::Prot;

/// PAGE_GUARD (見張りの修飾)
pub const PAGE_GUARD: u32 = 0x100;
/// PAGE_NOCACHE
pub const PAGE_NOCACHE: u32 = 0x200;

/// ページの保護の指定 (`PAGE_*`)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageProtect {
    /// PAGE_NOACCESS
    NoAccess,
    /// PAGE_READONLY
    ReadOnly,
    /// PAGE_READWRITE
    ReadWrite,
    /// PAGE_EXECUTE (kome の権限は PAGE_EXECUTE_READ と同じで、違いは [`sake_kernel32_core::memory::marks::Marks`] が覚える)
    Execute,
    /// PAGE_EXECUTE_READ
    ExecuteRead,
    /// PAGE_EXECUTE_READWRITE
    ExecuteReadWrite,
}

impl PageProtect {
    /// kome の権限が互いに違う五つの指定。
    const ALL: [PageProtect; 5] = [PageProtect::NoAccess, PageProtect::ReadOnly, PageProtect::ReadWrite, PageProtect::ExecuteRead, PageProtect::ExecuteReadWrite];

    /// `PAGE_*` の値。
    ///
    /// # 契約
    /// - 後: `PAGE_*` の値 ([`protect`] の逆) @test(every_protect_value_has_one_meaning)
    #[must_use]
    ///
    /// 篩型で絞らない: 語はどの値でも (ゲストとの間で移すだけ)
    pub const fn value(self) -> u32 {
        match self {
            PageProtect::NoAccess => 0x01,
            PageProtect::ReadOnly => 0x02,
            PageProtect::ReadWrite => 0x04,
            PageProtect::Execute => 0x10,
            PageProtect::ExecuteRead => 0x20,
            PageProtect::ExecuteReadWrite => 0x40,
        }
    }

    /// kome の権限から。
    ///
    /// # 契約
    /// - 拒む: 五つの指定のどれの権限でもなければ `None`
    /// - 後: 権限が `prot` の指定 ([`PageProtect::prot`] の逆。PAGE_EXECUTE は PAGE_EXECUTE_READ と答える) @test(every_protect_value_has_one_meaning)
    #[must_use]
    pub fn from_prot(prot: Prot) -> Option<PageProtect> {
        PageProtect::ALL.into_iter().find(|candidate| candidate.prot() == prot)
    }

    /// kome の権限。
    ///
    /// # 契約
    /// - 後: kome の権限 @test(sake::headless the_default_host_matches_windows)
    #[must_use]
    pub const fn prot(self) -> Prot {
        match self {
            PageProtect::NoAccess => Prot::NONE,
            PageProtect::ReadOnly => Prot::READ,
            PageProtect::ReadWrite => Prot::READ_WRITE,
            PageProtect::Execute | PageProtect::ExecuteRead => Prot::READ_EXECUTE,
            PageProtect::ExecuteReadWrite => Prot::READ_WRITE_EXECUTE,
        }
    }
}

/// 五つの権限の一つと、見張りの修飾 (PAGE_GUARD) の有無。Windows は PAGE_NOACCESS に見張りを付けさせない
/// (guest/guard.golden の alloc.noaccess_guard・protect.noaccess_guard) ので、作る口 [`protect`] は
/// その組を作らない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Protection {
    /// 見張りの下の権限。
    page: PageProtect,
    /// 見張りがあるか。
    guard: bool,
}

impl Protection {
    /// 見張りの無い権限。
    ///
    /// # 契約
    /// - 後: 権限 `page` で見張りの無い指定 @test(every_protect_value_has_one_meaning)
    #[must_use]
    pub const fn plain(page: PageProtect) -> Protection {
        Protection { page, guard: false }
    }

    /// 見張りの下の権限。
    ///
    /// # 契約
    /// - 後: 見張りを除いた指定 @test(tests::every_protect_value_has_one_meaning)
    #[must_use]
    pub const fn page(self) -> PageProtect {
        self.page
    }

    /// 見張りがあるか。
    ///
    /// # 契約
    /// - 後: PAGE_GUARD を含むなら真 @test(tests::every_protect_value_has_one_meaning)
    #[must_use]
    pub const fn is_guarded(self) -> bool {
        self.guard
    }

    /// `PAGE_*` の値 (見張りがあれば PAGE_GUARD を足す)。
    ///
    /// # 契約
    /// - 後: 権限の `PAGE_*` に、見張りがあれば PAGE_GUARD を足した値 ([`protect`] の逆) @test(every_protect_value_has_one_meaning)
    ///
    /// 篩型で絞らない: `PAGE_*` は値の集まりで、範囲で述べる数ではない
    #[must_use]
    pub const fn value(self) -> u32 {
        self.page.value() | if self.guard { PAGE_GUARD } else { 0 }
    }

    /// kome の権限 (見張りがあれば kome の見張りの印を付ける)。
    ///
    /// # 契約
    /// - 後: 権限の kome の権限に、見張りがあれば見張りの印を付けた権限 @test(every_protect_value_has_one_meaning) @test(sake::guests guard::the_default_host_matches_windows)
    #[must_use]
    pub const fn prot(self) -> Prot {
        let prot = self.page.prot();
        if self.guard { prot.guarded() } else { prot }
    }

    /// kome の権限から。
    ///
    /// # 契約
    /// - 拒む: 見張りの下が五つの権限のどれでもないか、見張りのある PAGE_NOACCESS なら `None`
    /// - 後: 権限が `prot` の指定 ([`Protection::prot`] の逆。PAGE_EXECUTE は PAGE_EXECUTE_READ と答える) @test(every_protect_value_has_one_meaning)
    #[must_use]
    pub fn from_prot(prot: Prot) -> Option<Protection> {
        let page = PageProtect::from_prot(prot.unguarded())?;
        let guard = prot.is_guarded();
        (!guard || page != PageProtect::NoAccess).then_some(Protection { page, guard })
    }
}

/// 保護の指定を解釈した結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Protect {
    /// 扱える指定。
    Valid(Protection),
    /// Windows が `ERROR_INVALID_PARAMETER` で拒む指定。
    Invalid,
    /// 書くまでの写しの指定 (PAGE_WRITECOPY・PAGE_EXECUTE_WRITECOPY)。写像とイメージのページだけに付き、書いた後の権限を持つ。
    WriteCopy(Protection),
    /// 対応範囲に無い指定 (PAGE_NOCACHE・PAGE_WRITECOMBINE のキャッシュの指定)。
    PageCache,
}

/// `PAGE_*` の値を解釈する。
///
/// # 契約
/// - 後: `PAGE_*` の値の解釈。六つの権限はそのまま、PAGE_NOACCESS の他の五つには PAGE_GUARD を付けられる。PAGE_GUARD だけ・PAGE_NOACCESS|PAGE_GUARD・PAGE_GUARD|PAGE_NOCACHE は無効 (guest/guard.golden の alloc.* と protect.*)。書くまでの写しは書いた後の権限の [`Protect::WriteCopy`]。他の修飾は扱わない。他は無効 @kani(protect_values_round_trip) @test(every_protect_value_has_one_meaning) @test(sake::guests guard::the_default_host_matches_windows)
#[must_use]
///
/// 篩型で絞らない: 収まりはビットごとの演算の性質で Flux は追えない (docs/flux.md)
pub const fn protect(value: u32) -> Protect {
    let guard = value & PAGE_GUARD != 0;
    if guard && value & PAGE_NOCACHE != 0 {
        return Protect::Invalid;
    }
    // PAGE_NOCACHE・PAGE_WRITECOMBINE は扱わない。
    if value & 0x600 != 0 {
        return Protect::PageCache;
    }
    let page = match value & !PAGE_GUARD {
        0x01 if !guard => PageProtect::NoAccess,
        0x02 => PageProtect::ReadOnly,
        0x04 => PageProtect::ReadWrite,
        0x20 => PageProtect::ExecuteRead,
        0x40 => PageProtect::ExecuteReadWrite,
        0x08 => return Protect::WriteCopy(Protection { page: PageProtect::ReadWrite, guard }),
        0x80 => return Protect::WriteCopy(Protection { page: PageProtect::ExecuteReadWrite, guard }),
        0x10 => PageProtect::Execute,
        _ => return Protect::Invalid,
    };
    Protect::Valid(Protection { page, guard })
}

/// 実行だけの権限 (PAGE_EXECUTE) と覚えたページの見え方。`shown` の見張りの修飾は残す。
///
/// # 契約
/// - 後: PAGE_EXECUTE に `shown` の PAGE_GUARD を足した値 @test(tests::an_execute_only_page_keeps_its_guard)
#[must_use]
pub const fn executed(shown: u32) -> u32 {
    PageProtect::Execute.value() | (shown & PAGE_GUARD)
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
