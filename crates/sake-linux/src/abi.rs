//! 動かせる実行ファイルの種類ごとの、Linux の決まり: 語の幅、番地の範囲、CPU の名前。
//!
//! 値は、番地の無作為化を切った Linux (`setarch -R`) のもの。i386 は x86-64 のカーネルの 32 ビットのプロセス、Arm64 は 4 KiB の
//! ページと 48 ビットの番地のカーネルのプロセス。

use std::ffi::CStr;

use kome::AddrWidth;
use sake_mem::guest::le_bytes;
use sake_cpu::alu::low32;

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

    /// ELF_ET_DYN_BASE。番地の決まっていない実行ファイルを動的リンカと使うときは、これを区画の揃えへ下げた所に置く。
    /// 動的リンカを使わないものは、これをページの境へ上げた所から brk を始める。
    ///
    /// # 契約
    /// - 後: 番地の無作為化を切った Linux の値 (i386 は 0x56555000、Arm64 は利用者の番地の 3 分の 2) @test(dynamic_programs_start_like_linux) @test(arm64_dynamic_programs_start_like_linux)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u64{v: v <= 0xAAAA_AAAA_AAAA})]
    pub(crate) const fn relocation_base(self) -> u64 {
        match self {
            Abi::I386 => 0x5655_5000,
            Abi::Arm64 => 0xAAAA_AAAA_AAAA,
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
    pub const fn untagged(self, at: u64) -> u64 {
        match self {
            Abi::I386 => at,
            Abi::Arm64 => if at & 1 << 55 == 0 { at & 0x00FF_FFFF_FFFF_FFFF } else { at },
        }
    }

    /// `at` から `len` バイトが、利用者の番地に収まるか (access_ok)。カーネルは、収まらない範囲へは一バイトも写さない。
    ///
    /// # 契約
    /// - 後: Arm64 は、範囲の終わりが利用者の番地の終わり以下なら真。i386 の番地と長さは 32 ビットなので、64 ビットのカーネルの範囲にいつも収まる @test(sake-linux abi::tests::ranges_past_the_end_are_out_of_reach)
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[must_use]
    pub const fn reaches(self, at: u64, len: u64) -> bool {
        match self {
            Abi::I386 => true,
            Abi::Arm64 => match at.checked_add(len) {
                Some(end) => end <= self.task_end(),
                None => false,
            },
        }
    }

    /// 番地を見る前に断られない、最も長いマッピングのバイト数。`lowest` は置ける最も低い番地。
    ///
    /// # 契約
    /// - 後: i386 は利用者の番地の全て、Arm64 はそのうち `lowest` より上の長さ @test(sake-linux mman::tests::arm64_places_memory_where_linux_does)
    ///
    /// 篩型で絞らない: 番地はどの値でも (引くだけ)
    #[must_use]
    pub const fn longest(self, lowest: u64) -> u64 {
        match self {
            Abi::I386 => self.task_end(),
            Abi::Arm64 => self.task_end().saturating_sub(lowest),
        }
    }

    /// 開くときの旗の、この CPU の値と i386 の値の読み替え。逆向きも同じ読み替えになる。
    ///
    /// # 契約
    /// - 後: Arm64 は `O_DIRECTORY`・`O_NOFOLLOW` (ビット 14・15) と `O_DIRECT`・`O_LARGEFILE` (ビット 16・17) を入れ替えた値。i386 は `flags` @kani(linux_open_flags) @test(sake-linux abi::tests::open_flags_change_places)
    ///
    /// 篩型で絞らない: 旗はどの値でも (ゲストが決める)
    #[must_use]
    pub const fn open_flags(self, flags: u32) -> u32 {
        match self {
            Abi::I386 => flags,
            Abi::Arm64 => flags & !0o740_000 | flags >> 2 & 0o140_000 | (flags & 0o140_000) << 2,
        }
    }

    /// 開くときに、いつも付く旗 (i386 の値)。
    ///
    /// # 契約
    /// - 後: 64 ビットのプロセスなら `O_LARGEFILE`、32 ビットなら無い @test(sake-linux::arm64 arm64::programs_end_like_linux)
    ///
    /// 篩型で絞らない: 旗の組で、大きさとしては使わない
    #[must_use]
    pub const fn opens_large(self) -> u32 {
        match self.width() {
            AddrWidth::Bits32 => 0,
            AddrWidth::Bits64 => 0o100_000,
        }
    }

    /// 引数で渡された `long` の値。
    ///
    /// # 契約
    /// - 後: 幅の桁の、符号つきの値 @test(sake-linux abi::tests::positions_are_read_at_the_width_of_the_process)
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[must_use]
    pub fn signed(self, argument: u64) -> i64 {
        match self.width() {
            AddrWidth::Bits32 => i64::from(low32(argument).cast_signed()),
            AddrWidth::Bits64 => argument.cast_signed(),
        }
    }

    /// 引数で渡された 64 ビットの位置。32 ビットのプロセスは、下の半分と上の半分を二つの引数で渡す。
    ///
    /// # 契約
    /// - 後: i386 は二つの引数を合わせた値、Arm64 は一つ目の引数だけの値 @test(sake-linux abi::tests::positions_are_read_at_the_width_of_the_process)
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[must_use]
    pub const fn position(self, [first, second]: [u64; 2]) -> i64 {
        match self.width() {
            AddrWidth::Bits32 => {
                let [a, b, c, d, ..] = first.to_le_bytes();
                let [e, f, g, h, ..] = second.to_le_bytes();
                i64::from_le_bytes([a, b, c, d, e, f, g, h])
            }
            AddrWidth::Bits64 => first.cast_signed(),
        }
    }

    /// C の `long` のバイト数。
    ///
    /// # 契約
    /// - 後: 幅のバイト数 @test(sake-linux abi::tests::words_read_back)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> usize{v: v == 4 || v == 8})]
    pub const fn word(self) -> usize {
        match self.width() {
            AddrWidth::Bits32 => 4,
            AddrWidth::Bits64 => 8,
        }
    }

    /// `long` の並び `words` のメモリの並び。
    ///
    /// # 契約
    /// - 後: 下の桁から並べたバイト列。幅に収まらない上の桁は、C の代入と同じく落ちる @test(sake-linux abi::tests::words_read_back)
    ///
    /// 篩型で絞らない: 語はどの値でも (並べるだけ)
    #[must_use]
    pub fn encode(self, words: &[u64]) -> Vec<u8> {
        match self.width() {
            AddrWidth::Bits32 => words.iter().flat_map(|word| low32(*word).to_le_bytes()).collect(),
            AddrWidth::Bits64 => le_bytes(words),
        }
    }

    /// メモリの並び `bytes` の `long` の並び。
    ///
    /// # 契約
    /// - 後: [`Abi::encode`] の逆。語に満たない終わりは読まない @test(sake-linux abi::tests::words_read_back)
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (語の数だけ読む)
    #[must_use]
    pub fn decode(self, bytes: &[u8]) -> Vec<u64> {
        match self.width() {
            AddrWidth::Bits32 => bytes.as_chunks::<4>().0.iter().map(|word| u64::from(u32::from_le_bytes(*word))).collect(),
            AddrWidth::Bits64 => bytes.as_chunks::<8>().0.iter().map(|word| u64::from_le_bytes(*word)).collect(),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges_past_the_end_are_out_of_reach() {
        let end = Abi::Arm64.task_end();
        let reached = [(0, 0), (end, 0), (end - 1, 1), (end - 1, 2), (end + 1, 0), (1 << 56, 1), (u64::MAX, 1), (0, u64::MAX)].map(|(at, len)| Abi::Arm64.reaches(at, len));
        assert_eq!(reached, [true, true, true, false, false, false, false, false]);
        assert!(Abi::I386.reaches(u64::from(u32::MAX), u64::from(u32::MAX)));
    }

    #[test]
    fn open_flags_change_places() {
        // (Arm64 の fcntl.h の O_DIRECTORY・O_NOFOLLOW・O_DIRECT・O_LARGEFILE と、i386 のもの)
        let pairs = [(0o40_000, 0o200_000), (0o100_000, 0o400_000), (0o200_000, 0o40_000), (0o400_000, 0o100_000), (0o2_003_777, 0o2_003_777)];
        for (own, common) in pairs {
            assert_eq!((Abi::Arm64.open_flags(own), Abi::Arm64.open_flags(common), Abi::I386.open_flags(own)), (common, own, own));
        }
    }

    #[test]
    fn positions_are_read_at_the_width_of_the_process() {
        let (low, high) = (0xFFFF_FFFE, 1);
        assert_eq!([Abi::I386, Abi::Arm64].map(|abi| (abi.signed(low), abi.position([low, high]))), [(-2, 0x1_FFFF_FFFE), (0xFFFF_FFFE, 0xFFFF_FFFE)]);
        assert_eq!((Abi::Arm64.signed(u64::MAX), Abi::Arm64.position([u64::MAX, 0])), (-1, -1));
    }

    #[test]
    fn words_read_back() {
        let words = [1, 0x1_0000_0002, u64::MAX];
        assert_eq!(Abi::Arm64.decode(&Abi::Arm64.encode(&words)), words);
        assert_eq!(Abi::I386.decode(&Abi::I386.encode(&words)), [1, 2, u64::from(u32::MAX)]);
        assert_eq!([Abi::I386, Abi::Arm64].map(|abi| (abi.word(), abi.encode(&words).len())), [(4, 12), (8, 24)]);
        assert_eq!(Abi::Arm64.decode(&[1; 15]).len(), 1);
    }
}
