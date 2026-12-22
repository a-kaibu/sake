//! 動かせる実行ファイルの種類ごとの、Linux の決まり: 語の幅、番地の範囲、CPU の名前。
//!
//! 値は、番地の無作為化を切った Linux (`setarch -R`) のもの。i386 は x86-64 のカーネルの 32 ビットのプロセス、Arm64 は 4 KiB の
//! ページと 48 ビットの番地のカーネルのプロセス。

use std::ffi::CStr;

use kome::AddrWidth;

#[cfg(kani)]
mod proofs;

/// スタックのために空ける幅 (mmap の下端の決め方の MIN_GAP)。
const STACK_ROOM: u64 = 128 * 1024 * 1024;

/// 実行ファイルの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Abi {
    /// i386。
    I386,
    /// Arm64 (AArch64)。
    Arm64,
}

impl Abi {
    /// 番地と、C の `long`・`size_t` の幅。
    ///
    /// # 契約
    /// - 後: i386 は 32 ビット、Arm64 は 64 ビット @test(sake-linux stack::tests::the_stack_reads_back_what_was_given)
    #[must_use]
    pub const fn width(self) -> AddrWidth {
        match self {
            Abi::I386 => AddrWidth::Bits32,
            Abi::Arm64 => AddrWidth::Bits64,
        }
    }

    /// 利用者の番地の終わり (含まない)。最初のスタックもここで終わる (TASK_SIZE)。
    ///
    /// # 契約
    /// - 後: ページの境で、利用者が使える番地の全てより上 @test(the_first_stack_is_the_one_linux_makes)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u64{v: v <= 0x1_0000_0000_0000})]
    pub const fn task_end(self) -> u64 {
        match self {
            Abi::I386 => 0xFFFF_E000,
            Abi::Arm64 => 0x1_0000_0000_0000,
        }
    }

    /// 新しいマッピングを上から下へ置く範囲の終わり。
    ///
    /// # 契約
    /// - 後: 利用者の番地の終わりから、スタックのための 128 MiB を引いた所 @test(memory_calls_match_linux)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u64{v: v <= 0x1_0000_0000_0000})]
    pub const fn mmap_base(self) -> u64 {
        self.task_end().saturating_sub(STACK_ROOM)
    }

    /// 上から下へ置けないときに、下から上へ探す始まり (TASK_UNMAPPED_BASE)。
    ///
    /// # 契約
    /// - 後: i386 は利用者の番地の 3 分の 1、Arm64 は 4 分の 1 を、ページの境へ切り上げた所 @test(memory_calls_match_linux)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u64{v: v <= 0x1_0000_0000_0000})]
    pub const fn bottom_up_base(self) -> u64 {
        match self {
            Abi::I386 => 0x5555_5000,
            Abi::Arm64 => 0x4000_0000_0000,
        }
    }

    /// プロセスが置ける最も低い番地 (vm.mmap_min_addr) の既定。プロセスは、これを越える特権 (CAP_SYS_RAWIO) を持たない。
    ///
    /// # 契約
    /// - 後: i386 は 64 KiB、Arm64 は 32 KiB @test(sake-linux mman::tests::arm64_places_memory_where_linux_does)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u64{v: v <= 0x1_0000})]
    pub const fn lowest(self) -> u64 {
        match self {
            Abi::I386 => 0x1_0000,
            Abi::Arm64 => 0x8000,
        }
    }

    /// 長さがこの倍数の新しいマッピングを、この境に揃えて置く幅 (THP の一つの大きなページ)。32 ビットのプロセスでは揃えない。
    ///
    /// # 契約
    /// - 拒む: 揃えないプロセスなら `None`
    /// - 後: 64 ビットのプロセスなら 2 MiB @test(sake-linux mman::tests::arm64_places_memory_where_linux_does)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> Option<u64{v: v == 0x20_0000}>)]
    pub const fn huge_page(self) -> Option<u64> {
        match self {
            Abi::I386 => None,
            Abi::Arm64 => Some(0x20_0000),
        }
    }

    /// 番地 `at` から、munmap と mprotect が見ない上のバイトを除く。
    ///
    /// # 契約
    /// - 後: Arm64 で、ビット 55 が 0 なら上の 8 ビットを 0 にした番地。他は `at` @kani(linux_untagged_addresses)
    ///
    /// 篩型で絞らない: 番地はどの値でも (ゲストが決める)
    #[must_use]
    #[flux_rs::spec(fn(Self, u64) -> u64)]
    pub const fn untagged(self, at: u64) -> u64 {
        match self {
            Abi::I386 => at,
            Abi::Arm64 => if at & 1 << 55 == 0 { at & 0x00FF_FFFF_FFFF_FFFF } else { at },
        }
    }

    /// CPU の名前 (AT_PLATFORM)。uname の答えも同じ名前。
    ///
    /// # 契約
    /// - 後: カーネルの付ける名前 @test(the_first_stack_is_the_one_linux_makes)
    #[must_use]
    pub const fn platform(self) -> &'static CStr {
        match self {
            Abi::I386 => c"i686",
            Abi::Arm64 => c"aarch64",
        }
    }
}
