//! 登録するバッファ (`IORING_REGISTER_BUFFERS`) の確かめと、固定の読み書きが指す範囲。

use core::ops::Range;

use crate::errno::Errno;

/// 一度に登録できる個数 (`IORING_MAX_REG_BUFFERS`)。
const MOST_BUFFERS: u32 = 1 << 14;
/// 一つのバッファの長さの上限。
const LONGEST: u64 = 1 << 30;
/// ページのバイト数。
const PAGE: u64 = 4096;

/// 登録を頼まれた個数が受け付けられるか。
///
/// # 契約
/// - 拒む: 0 か `IORING_MAX_REG_BUFFERS` より多ければ EINVAL
/// - 後: 他は受け付ける @test(sake-linux-core uring::tests::buffering::a_buffer_covers_its_own_pages)
pub const fn admits_buffers(count: u32) -> Result<(), Errno> {
    if count == 0 || count > MOST_BUFFERS { Err(Errno::Invalid) } else { Ok(()) }
}

/// 登録する `struct iovec` の一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Vector {
    /// `iov_base`。
    pub base: u64,
    /// `iov_len`。
    pub length: u64,
}

/// 固定するバッファ。番地と長さ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Registration {
    base: u64,
    length: u64,
}

impl Vector {
    /// 確かめた結果の、固定するバッファ。空の枠なら `None`。
    ///
    /// # 契約
    /// - 拒む: 番地が 0 で長さがある、番地があって長さが 0 か 1 GiB より長ければ EFAULT、終わりが番地を溢れれば EOVERFLOW
    /// - 後: 番地と長さが同じバッファ @test(sake-linux-core uring::tests::buffering::a_buffer_covers_its_own_pages)
    pub const fn region(self) -> Result<Option<Registration>, Errno> {
        let Vector { base, length } = self;
        if base == 0 {
            return if length == 0 { Ok(None) } else { Err(Errno::BadAddress) };
        }
        if length == 0 || length > LONGEST {
            return Err(Errno::BadAddress);
        }
        if base.checked_add(length.saturating_add(PAGE - 1)).is_none() {
            return Err(Errno::Overflow);
        }
        Ok(Some(Registration { base, length }))
    }
}

impl Registration {
    /// バッファに触れるページの範囲。
    ///
    /// # 契約
    /// - 後: バッファを含む、ページの境の最も小さい範囲 @test(sake-linux-core uring::tests::buffering::a_buffer_covers_its_own_pages)
    #[must_use]
    pub const fn pages(self) -> Range<u64> {
        let end = self.base.saturating_add(self.length).saturating_add(PAGE - 1);
        (self.base / PAGE).saturating_mul(PAGE)..(end / PAGE).saturating_mul(PAGE)
    }

    /// `address` から `length` バイトの、[`Registration::pages`] の先頭からの位置。
    ///
    /// # 契約
    /// - 拒む: バッファの中に収まらなければ EFAULT
    /// - 後: ページの先頭からの位置 @test(sake-linux-core uring::tests::buffering::a_buffer_covers_its_own_pages)
    pub const fn within(self, Wanted { address, length }: Wanted) -> Result<u64, Errno> {
        let Some(end) = address.checked_add(length) else { return Err(Errno::BadAddress) };
        if address < self.base || end > self.base.saturating_add(self.length) {
            return Err(Errno::BadAddress);
        }
        Ok(address.saturating_sub((self.base / PAGE).saturating_mul(PAGE)))
    }
}

/// 固定の読み書きが指す範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wanted {
    /// 番地。
    pub address: u64,
    /// 長さ。
    pub length: u64,
}
