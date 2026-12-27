//! 計算の段 (Dispatch) の、状態を持たない決まり。

use crate::resource::Shape;
use crate::view::{Dimension, View};

/// 組の数が、どの向きも 65535 までか。
///
/// # 契約
/// - 後: D3D11 の上限 (D3D11_CS_DISPATCH_MAX_THREAD_GROUPS_PER_DIMENSION) まで @test(tests::a_dispatch_holds_up_to_65535_groups)
#[must_use]
pub const fn dispatchable(groups: [u32; 3]) -> bool {
    let [across, down, deep] = groups;
    across <= 65535 && down <= 65535 && deep <= 65535
}

/// 型のある 32 ビットの整数のバッファの見え方が見せる要素の範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bound {
    /// 最初の要素。
    first: u32,
    /// 要素の数。
    count: u32,
}

/// DXGI_FORMAT_R32_UINT。
const R32_UINT: u32 = 0x2A;

impl Bound {
    /// 見え方 `view` の範囲。`shape` は見る資源の形。
    ///
    /// # 契約
    /// - 拒む: R32_UINT のバッファの要素の見え方でなければ `None`
    /// - 後: 最初の要素と数 @test(tests::a_bound_view_addresses_its_elements)
    #[must_use]
    pub fn of<R: PartialEq>(view: &View<R>, shape: Shape) -> Option<Self> {
        let (first, count) = view.range.slices;
        (shape == Shape::Buffer && view.format == R32_UINT && view.dimension == Dimension::Elements && !view.words()).then_some(Bound { first, count })
    }

    /// 見え方の `element` 番目の要素の、資源の中のバイトの位置。
    ///
    /// # 契約
    /// - 拒む: 範囲の外なら `None`
    /// - 後: 4 バイトずつの位置 @test(tests::a_bound_view_addresses_its_elements)
    #[must_use]
    pub fn offset(self, element: u32) -> Option<u32> {
        (element < self.count).then_some(())?;
        self.first.checked_add(element)?.checked_mul(4)
    }
}

#[cfg(test)]
mod tests {
    use super::{Bound, dispatchable};
    use proptest::prelude::{any, prop_assert_eq, proptest};

    proptest! {
        #[test]
        fn a_dispatch_is_bounded_in_every_direction(groups in any::<[u32; 3]>()) {
            prop_assert_eq!(dispatchable(groups), groups.iter().all(|count| *count < 0x1_0000));
        }

        #[test]
        fn an_element_is_four_bytes_past_the_first(first in 0..1000u32, count in 0..1000u32, element in 0..2000u32) {
            let bound = Bound { first, count };
            prop_assert_eq!(bound.offset(element), (element < count).then(|| first.wrapping_add(element).wrapping_mul(4)));
        }
    }

    #[test]
    fn a_dispatch_holds_up_to_65535_groups() {
        assert!(dispatchable([65535, 1, 0]));
        assert!(!dispatchable([1, 65536, 1]));
    }

    #[test]
    fn a_bound_view_addresses_its_elements() {
        let bound = Bound { first: 2, count: 3 };
        assert_eq!(bound.offset(0), Some(8));
        assert_eq!(bound.offset(2), Some(16));
        assert_eq!(bound.offset(3), None);
    }
}
