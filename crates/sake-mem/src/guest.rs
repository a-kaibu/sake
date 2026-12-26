//! ゲストから見た値の型。ホストのポインタや実体の中の位置と混ぜない。

use sake_save::Save;
use kome::{GuestAddr, GuestRange};

/// ページの大きさ (マッピングの粒度)。
pub use sake_guestmem::PAGE;
/// 長さと添字の幅の変換。
pub use sake_num::{host_len, len32, len64};
/// 領域を確保するときの粒度。
pub const GRANULE: u32 = 0x1_0000;

/// 32 ビットのゲストの仮想アドレス。
///
/// ホストのポインタにも、配列の添字にもならない。メモリの内容は [`crate::mem::Memory`] を通して読む。
///
/// ```compile_fail
/// let bytes = [0u8; 4];
/// let _ = bytes[sake_mem::guest::Va::new(0)];
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
#[save(transparent)]
pub struct Va(u32);

impl Va {
    /// 数値から作る。
    ///
    /// # 契約
    /// - 後: 数値 `value` のアドレス @test(addresses_follow_wide_arithmetic)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    pub const fn new(value: u32) -> Va {
        Va(value)
    }

    /// ゲストのアドレスとしての数値。
    ///
    /// # 契約
    /// - 後: ゲストのアドレスとしての数値 @test(addresses_follow_wide_arithmetic)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    pub const fn get(self) -> u32 {
        self.0
    }

    /// `by` バイト先。アドレス空間の終わりを越えたら先頭へ回る (CPU の計算と同じ)。
    ///
    /// # 契約
    /// - 後: `by` バイト先 (2^32 で割った余り) @test(addresses_follow_wide_arithmetic)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    pub const fn wrapping_add(self, by: u32) -> Va {
        Va(self.0.wrapping_add(by))
    }

    /// `by` バイト先。アドレス空間の終わりを越えるなら `None`。
    ///
    /// # 契約
    /// - 拒む: アドレス空間の終わりを越えるなら `None`
    /// - 後: `by` バイト先 @test(addresses_follow_wide_arithmetic)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    pub const fn checked_add(self, by: u32) -> Option<Va> {
        match self.0.checked_add(by) {
            Some(value) => Some(Va(value)),
            None => None,
        }
    }

    /// kome のアドレス。
    ///
    /// # 契約
    /// - 後: 0 拡張した kome のアドレス (`from_kome` で戻る) @test(addresses_follow_wide_arithmetic)
    #[must_use]
    pub const fn kome(self) -> GuestAddr {
        // 0 拡張。`u64::from` は const fn で使えない。
        let [a, b, c, d] = self.0.to_le_bytes();
        GuestAddr::new(u64::from_le_bytes([a, b, c, d, 0, 0, 0, 0]))
    }

    /// kome のアドレスから作る。32 ビットに収まらなければ `None`。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `None`
    /// - 後: 同じ数値のアドレス @test(addresses_follow_wide_arithmetic)
    #[must_use]
    pub fn from_kome(addr: GuestAddr) -> Option<Va> {
        u32::try_from(addr.get()).ok().map(Va)
    }

    /// ここから `len` バイトの範囲。`len` が 0 なら `None`。
    ///
    /// # 契約
    /// - 拒む: `len` が 0 (か範囲が終わりを越える) なら `None`
    /// - 後: ここから `len` バイトの範囲 @test(ranges_start_at_the_address)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    pub const fn range(self, len: u64) -> Option<GuestRange> {
        GuestRange::new(self.kome(), len)
    }
}

/// ポインタの幅のゲストの番地。32 ビットの呼び出しの番地も 64 ビットの呼び出しの番地も同じ型で受ける。
///
/// 4 GiB より下に在る番地だけが [`Va`] になる。取り出す口は [`Ptr::near`] だけなので、64 ビットの番地を黙って切り詰めた値は作れない。
///
/// ```compile_fail
/// let _: u32 = sake_mem::guest::Ptr::new(1).get();
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Ptr(u64);

impl Ptr {
    /// 数値から作る。
    ///
    /// 篩型で絞らない: 番地はどの値でも (写すだけ)
    #[must_use]
    pub const fn new(value: u64) -> Ptr {
        Ptr(value)
    }

    /// 4 GiB より下の番地なら、その番地。
    ///
    /// # 契約
    /// - 拒む: 4 GiB から先なら `None`
    /// - 後: 同じ数値の番地 @test(a_pointer_is_near_exactly_below_four_gib)
    ///
    /// 篩型で絞らない: 番地はどの値でも (収まらなければ断る)
    #[must_use]
    pub fn near(self) -> Option<Va> {
        u32::try_from(self.0).ok().map(Va)
    }
}

/// そろえる単位 (2 の冪)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct To(pub u32);

/// `value` を `align` (2 の冪) の倍数へ切り上げる。表現できなければ `None`。
///
/// # 契約
/// - 前: `align` は 2 の冪 @caller
/// - 拒む: 32 ビットで表せなければ `None`
/// - 後: `value` 以上で一番小さい `align` の倍数 @test(alignment_picks_the_nearest_multiple)
#[must_use]
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
pub const fn align_up(value: u32, To(align): To) -> Option<u32> {
    let mask = align.wrapping_sub(1);
    match value.checked_add(mask) {
        Some(sum) => Some(sum & !mask),
        None => None,
    }
}

/// `value` を `align` (2 の冪) の倍数へ切り下げる。
///
/// # 契約
/// - 前: `align` は 2 の冪 @caller
/// - 後: `value` 以下で一番大きい `align` の倍数 @test(alignment_picks_the_nearest_multiple)
#[must_use]
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
pub const fn align_down(value: u32, To(align): To) -> u32 {
    value & !align.wrapping_sub(1)
}

/// ページの倍数で 0 でない長さ。kome はページの倍数でない長さの確保を拒むので、確保する関数はこの型だけを受ける。
///
/// ```compile_fail
/// let raw: u32 = 0x1001;
/// let _: sake_mem::guest::PageLen = raw;
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PageLen(u32);

impl PageLen {
    /// 粒度一つ分。
    pub const GRANULE: PageLen = PageLen(GRANULE);

    /// `bytes` バイト (0 なら一バイトとして) を置ける最も短いページの並び。
    ///
    /// # 契約
    /// - 拒む: 32 ビットで表せなければ `None`
    /// - 後: `bytes` 以上で一番小さい、0 でないページの倍数 @test(page_lengths_are_whole_pages)
    #[must_use]
    ///
    /// 篩型で絞らない: 長さはどの値でも (切り上げるだけ)
    pub const fn covering(bytes: u32) -> Option<PageLen> {
        match align_up(bytes, To(PAGE)) {
            Some(0) => Some(PageLen(PAGE)),
            Some(len) => Some(PageLen(len)),
            None => None,
        }
    }

    /// `bytes` バイト (0 なら一バイトとして) を置ける最も短い、確保の粒度の並び。
    ///
    /// # 契約
    /// - 拒む: 32 ビットで表せなければ `None`
    /// - 後: `bytes` 以上で一番小さい、0 でない粒度の倍数 @test(page_lengths_are_whole_pages)
    #[must_use]
    ///
    /// 篩型で絞らない: 長さはどの値でも (切り上げるだけ)
    pub const fn granules(bytes: u32) -> Option<PageLen> {
        match align_up(bytes, To(GRANULE)) {
            Some(0) => Some(PageLen::GRANULE),
            Some(len) => Some(PageLen(len)),
            None => None,
        }
    }

    /// バイト数。
    ///
    /// # 契約
    /// - 後: 0 でないページの倍数 @test(page_lengths_are_whole_pages)
    #[must_use]
    ///
    /// 篩型で絞らない: 長さはどの値でも (写すだけ)
    pub const fn get(self) -> u32 {
        self.0
    }
}

pub use sake_num::low_half;

/// ゲストのメモリの範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Extent {
    /// 始まりの番地。
    pub at: u32,
    /// 長さ (バイト)。
    pub len: usize,
}

/// 二つの範囲が重なるか。
///
/// # 契約
/// - 後: 共に 0 でない長さで、重なる所があれば真 (32 ビットの終わりは越えないものとする) @kani(guest_ranges_overlap)
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[must_use]
pub fn overlaps(Extent { at: a, len: a_len }: Extent, Extent { at: b, len: b_len }: Extent) -> bool {
    let (a, b) = (u64::from(a), u64::from(b));
    let (a_end, b_end) = (a.saturating_add(len64(a_len)), b.saturating_add(len64(b_len)));
    a_len != 0 && b_len != 0 && a < b_end && b < a_end
}

/// 32 ビットの数を 64 ビットにする (const の関数で使えるように、バイトで写す)。
///
/// # 契約
/// - 後: 同じ値 @kani(acm_pcm_sizes)
///
/// 篩型で絞らない: 数はどの値でも (写すだけ)
#[must_use]
pub const fn long(value: u32) -> u64 {
    let [a, b, c, d] = value.to_le_bytes();
    u64::from_le_bytes([a, b, c, d, 0, 0, 0, 0])
}

/// ゲストのメモリに小さい端のバイトで並べる整数。
pub trait Little: Copy {
    /// 小さい端のバイトを `out` の後ろに足す。
    ///
    /// # 契約
    /// - 後: `out` の後ろに `self` の `to_le_bytes` が足された @test(little_endian_lists_join_their_bytes)
    /// - 変える: out
    ///
    /// 篩型で絞らない: 値はどの値でも (写すだけ)
    #[flux_rs::spec(fn(Self, &mut Vec<u8>))]
    fn extend_le(self, out: &mut Vec<u8>);
}

/// 整数の型ごとの [`Little`]。
macro_rules! little {
    ($($int:ty),*) => {$(
        impl Little for $int {
            fn extend_le(self, out: &mut Vec<u8>) {
                out.extend_from_slice(&self.to_le_bytes());
            }
        }
    )*};
}

little!(u16, u32, u64, i32, i64);

/// 整数の列を、ゲストのメモリに置く小さい端のバイト列にする (構造の欄、UTF-16 の文字列など)。
///
/// # 契約
/// - 後: 各値の小さい端のバイトを順につないだ列 @test(little_endian_lists_join_their_bytes)
#[must_use]
///
/// 篩型で絞らない: 切れ端はどの長さでも (写すだけ)
pub fn le_bytes<T: Little>(values: &[T]) -> Vec<u8> {
    let mut out = Vec::with_capacity(core::mem::size_of_val(values));
    for &value in values {
        value.extend_le(&mut out);
    }
    out
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
