//! IDirect3DVertexDeclaration9 の状態と、受ける要素の決まり。

use sake_save::Save;

use super::form::Element;

/// IDirect3DVertexDeclaration9 の状態。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Declaration {
    /// 装置のオブジェクト。
    device: u32,
    /// 要素 (終わりを含まない)。
    elements: Vec<Element>,
}

impl Declaration {
    /// 装置 `device` の、要素 `elements` の宣言。
    #[must_use]
    pub const fn new(device: u32, elements: Vec<Element>) -> Self {
        Declaration { device, elements }
    }

    /// 装置のオブジェクト。
    #[must_use]
    pub const fn device(&self) -> u32 {
        self.device
    }

    /// 要素 (終わりを含まない)。
    #[must_use]
    pub const fn elements(&self) -> &[Element] {
        self.elements.as_slice()
    }
}

/// 頂点の宣言の要素 `element` を、確かめずに受けてよいか。
///
/// # 契約
/// - 後: 流れ 0 の四の倍数の位置の、単精度か色の、普通の使い道の要素なら真 @test(tests::plain_elements_are_on_the_first_stream) @kani(d3d9_plain_elements)
#[must_use]
pub fn plain_element([place, form]: Element) -> bool {
    let [stream_low, stream_high, offset_low, _] = place.to_le_bytes();
    let [kind, method, usage, _] = form.to_le_bytes();
    (stream_low, stream_high) == (0, 0) && offset_low.is_multiple_of(4) && kind <= 4 && method == 0 && usage <= 13
}

pub mod calls;
#[cfg(test)]
mod tests;
