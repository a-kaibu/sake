//! 計算の段 (Dispatch) の、状態を持たない決まり。

use crate::draw::Span;
use crate::resource::{MISC_INDIRECT, MISC_STRUCTURED, Shape};
use crate::view::{Dimension, View};
use sake_raster::shading::element::{Element, Number, Pack};
use sake_raster::shading::program::Layout;

/// 組の数が、どの向きも 65535 までか。
///
/// # 契約
/// - 後: D3D11 の上限 (D3D11_CS_DISPATCH_MAX_THREAD_GROUPS_PER_DIMENSION) まで @test(tests::a_dispatch_holds_up_to_65535_groups)
#[must_use]
pub const fn dispatchable(groups: [u32; 3]) -> bool {
    let [across, down, deep] = groups;
    across <= 65535 && down <= 65535 && deep <= 65535
}

/// 間接の Dispatch の引数の置き場所。
#[derive(Clone, Copy, Debug)]
pub struct Stored {
    /// 引数のバッファの MiscFlags。
    pub misc: u32,
    /// 引数の位置。
    pub offset: u32,
}

/// 間接の Dispatch の引数の 3 語のバイト数。
const WORDS: u32 = 12;

impl Stored {
    /// 読むバイト数。
    ///
    /// # 契約
    /// - 拒む: 引数のバッファの旗が無いか、位置が 4 の倍数でなければ `None`
    /// - 後: 3 語ぶん @test(tests::indirect_groups_are_read_from_marked_aligned_places)
    #[must_use]
    pub const fn read_len(self) -> Option<u32> {
        if self.misc & MISC_INDIRECT == 0 || !self.offset.is_multiple_of(4) { None } else { Some(WORDS) }
    }
}

/// 引数のバイトの、三つの向きの組の数。
///
/// # 契約
/// - 拒む: 3 語に足りなければ `None`
/// - 後: x・y・z の順の語 @test(tests::indirect_groups_are_read_from_marked_aligned_places)
#[must_use]
pub const fn groups(bytes: &[u8]) -> Option<[u32; 3]> {
    match bytes.as_chunks::<4>().0 {
        [across, down, deep, ..] => Some([u32::from_le_bytes(*across), u32::from_le_bytes(*down), u32::from_le_bytes(*deep)]),
        _ => None,
    }
}

/// CopyStructureCount の行き先のバッファ。
#[derive(Clone, Copy, Debug)]
pub struct Destination {
    /// MiscFlags。
    pub misc: u32,
    /// バイト数。
    pub size: u32,
}

impl Destination {
    /// 位置 `offset` に数えを写すか。
    ///
    /// # 契約
    /// - 後: 構造の並びでないバッファの中の、4 の倍数の位置の 4 バイトだけ (他は実機が何も写さない) @test(tests::a_count_lands_in_aligned_words_of_plain_buffers) @test(sake::guests d3d11append::the_default_host_matches_windows)
    #[must_use]
    pub const fn takes(self, offset: u32) -> bool {
        self.misc & MISC_STRUCTURED == 0 && offset.is_multiple_of(4) && offset < self.size && self.size.saturating_sub(offset) >= 4
    }
}

/// DXGI_FORMAT_R32_TYPELESS。
const R32_TYPELESS: u32 = 0x27;
/// 生の見え方の旗 (D3D11_BUFFEREX_SRV_FLAG_RAW・D3D11_BUFFER_UAV_FLAG_RAW)。
const RAW: u32 = 1;

/// シェーダーの宣言と、見る資源の形。
#[derive(Clone, Copy, Debug)]
pub struct Expected {
    /// 宣言の並べ方。
    pub layout: Layout,
    /// 構造の並びのバッファなら、構造のバイト数。
    pub structure: Option<u32>,
}

/// 見え方 `view` が計算の段に見せる、資源の中のバイトの範囲。`shape` は見る資源の形。
///
/// # 契約
/// - 拒む: バッファでないか、宣言の並べ方と違う見え方 (型のある口は宣言の型の要素の形、生の口は R32_TYPELESS と生の旗、構造の口は同じ大きさの構造で、旗は追記か数えだけ) なら `None`
/// - 後: 最初の要素と数に要素のバイト数を掛けた範囲 @test(tests::a_window_is_the_viewed_elements) @test(sake::guests d3d11compute::the_default_host_matches_windows)
#[must_use]
pub fn window<R: PartialEq>(view: &View<R>, shape: Shape, Expected { layout, structure }: Expected) -> Option<(Span, Element)> {
    let (unit, element) = match layout {
        Layout::Typed(class) => {
            let element = element(view.format).filter(|element| element.class() == class)?;
            (view.dimension == Dimension::Elements && view.flags() == 0).then_some((element.size(), element))?
        }
        Layout::Raw => (view.format == R32_TYPELESS && view.flags() == RAW).then_some((4, Element::WORD))?,
        Layout::Structured(size) => (view.format == 0 && (view.flags() == 0 || view.counted()) && structure == Some(size)).then_some((size, Element::WORD))?,
    };
    (shape == Shape::Buffer).then_some(())?;
    Some((elements(view.range.slices, unit)?, element))
}

/// 型のあるバッファの見え方の形 `format` (DXGI_FORMAT) の要素。
///
/// # 契約
/// - 拒む: 測っていない形なら `None`
/// - 後: 形の並べ方と数の読み方 @test(tests::a_form_keeps_its_element_size) @test(sake::guests d3d11bufread::the_default_host_matches_windows)
#[must_use]
pub const fn element(format: u32) -> Option<Element> {
    use Number::{Float, Sint, Snorm, Uint, Unorm};
    let (pack, number) = match format {
        2 => (Pack::Longs(4), Float),
        3 => (Pack::Longs(4), Uint),
        4 => (Pack::Longs(4), Sint),
        6 => (Pack::Longs(3), Float),
        7 => (Pack::Longs(3), Uint),
        8 => (Pack::Longs(3), Sint),
        10 => (Pack::Words(4), Float),
        11 => (Pack::Words(4), Unorm),
        12 => (Pack::Words(4), Uint),
        13 => (Pack::Words(4), Snorm),
        14 => (Pack::Words(4), Sint),
        16 => (Pack::Longs(2), Float),
        17 => (Pack::Longs(2), Uint),
        18 => (Pack::Longs(2), Sint),
        24 => (Pack::Ten, Unorm),
        25 => (Pack::Ten, Uint),
        26 => (Pack::Eleven, Float),
        28 => (Pack::Bytes(4), Unorm),
        30 => (Pack::Bytes(4), Uint),
        31 => (Pack::Bytes(4), Snorm),
        32 => (Pack::Bytes(4), Sint),
        34 => (Pack::Words(2), Float),
        35 => (Pack::Words(2), Unorm),
        36 => (Pack::Words(2), Uint),
        37 => (Pack::Words(2), Snorm),
        38 => (Pack::Words(2), Sint),
        41 => (Pack::Longs(1), Float),
        42 => (Pack::Longs(1), Uint),
        43 => (Pack::Longs(1), Sint),
        49 => (Pack::Bytes(2), Unorm),
        50 => (Pack::Bytes(2), Uint),
        51 => (Pack::Bytes(2), Snorm),
        52 => (Pack::Bytes(2), Sint),
        54 => (Pack::Words(1), Float),
        56 => (Pack::Words(1), Unorm),
        57 => (Pack::Words(1), Uint),
        58 => (Pack::Words(1), Snorm),
        59 => (Pack::Words(1), Sint),
        61 => (Pack::Bytes(1), Unorm),
        62 => (Pack::Bytes(1), Uint),
        63 => (Pack::Bytes(1), Snorm),
        64 => (Pack::Bytes(1), Sint),
        87 => (Pack::Bgra, Unorm),
        _ => return None,
    };
    Some(Element { pack, number })
}

/// `first` 番から `count` 個の、`unit` バイトの要素の範囲。
///
/// # 契約
/// - 拒む: 32 ビットに収まらなければ `None`
/// - 後: 番号と数にバイト数を掛けた範囲 @test(tests::a_window_is_the_viewed_elements)
fn elements((first, count): (u32, u32), unit: u32) -> Option<Span> {
    Some(Span { offset: first.checked_mul(unit)?, len: count.checked_mul(unit)? })
}

#[cfg(test)]
mod tests {
    use super::{Destination, Span, Stored, dispatchable, elements, groups};
    use proptest::prelude::{any, prop_assert_eq, proptest};

    proptest! {
        #[test]
        fn a_form_keeps_its_element_size(format in 0..120u32) {
            let size = super::element(format).map(super::Element::size);
            prop_assert_eq!(size.is_some_and(|size| !(1..=16).contains(&size)), false);
        }

        #[test]
        fn a_count_lands_in_aligned_words_of_plain_buffers(misc in any::<u32>(), size in any::<u32>(), offset in any::<u32>()) {
            let takes = misc & 0x40 == 0 && offset % 4 == 0 && u64::from(offset) + 4 <= u64::from(size);
            prop_assert_eq!(Destination { misc, size }.takes(offset), takes);
        }

        #[test]
        fn indirect_groups_are_read_from_marked_aligned_places(misc in any::<u32>(), offset in any::<u32>(), words in any::<[u32; 3]>(), short in 0..12usize) {
            let readable = misc & 0x10 != 0 && offset % 4 == 0;
            prop_assert_eq!(Stored { misc, offset }.read_len(), readable.then_some(12));
            let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
            prop_assert_eq!(groups(&bytes), Some(words));
            prop_assert_eq!(groups(&bytes[..short]), None);
        }

        #[test]
        fn a_dispatch_is_bounded_in_every_direction(groups in any::<[u32; 3]>()) {
            prop_assert_eq!(dispatchable(groups), groups.iter().all(|count| *count < 0x1_0000));
        }

        #[test]
        fn a_window_is_the_viewed_elements(first in 0..1000u32, count in 0..1000u32, unit in 1..2048u32) {
            prop_assert_eq!(elements((first, count), unit), Some(Span { offset: first.wrapping_mul(unit), len: count.wrapping_mul(unit) }));
            prop_assert_eq!(elements((u32::MAX, count), unit.max(2)), None);
        }
    }

    #[test]
    fn a_dispatch_holds_up_to_65535_groups() {
        assert!(dispatchable([65535, 1, 0]));
        assert!(!dispatchable([1, 65536, 1]));
    }
}
