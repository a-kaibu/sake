//! 比較とステンシルの判定。

/// 比べ方 (D3DCMPFUNC)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Compare {
    /// いつも偽。
    Never,
    /// 小さければ真。
    Less,
    /// 等しければ真。
    Equal,
    /// 小さいか等しければ真。
    LessEqual,
    /// 大きければ真。
    Greater,
    /// 違えば真。
    NotEqual,
    /// 大きいか等しければ真。
    GreaterEqual,
    /// いつも真。
    Always,
}

impl Compare {
    /// 番号 `code` (D3DCMPFUNC) の比べ方。
    ///
    /// # 契約
    /// - 拒む: 1 から 8 でなければ `None`
    /// - 後: 番号の比べ方 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    #[must_use]
    pub const fn of(code: u32) -> Option<Self> {
        Some(match code {
            1 => Compare::Never,
            2 => Compare::Less,
            3 => Compare::Equal,
            4 => Compare::LessEqual,
            5 => Compare::Greater,
            6 => Compare::NotEqual,
            7 => Compare::GreaterEqual,
            8 => Compare::Always,
            _ => return None,
        })
    }

    /// `new` を `old` と比べた答え。
    ///
    /// # 契約
    /// - 後: 比べ方の式の真偽 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    #[must_use]
    pub fn holds<T: PartialOrd>(self, new: T, old: T) -> bool {
        match self {
            Compare::Never => false,
            Compare::Less => new < old,
            Compare::Equal => new == old,
            Compare::LessEqual => new <= old,
            Compare::Greater => new > old,
            Compare::NotEqual => new != old,
            Compare::GreaterEqual => new >= old,
            Compare::Always => true,
        }
    }
}

/// ステンシルの値の変え方 (D3DSTENCILOP)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StencilOp {
    /// 変えない。
    Keep,
    /// 0。
    Zero,
    /// 比べる値。
    Replace,
    /// 1 を足して端で止める。
    IncrementClamped,
    /// 1 を引いて端で止める。
    DecrementClamped,
    /// 桁を裏返す。
    Invert,
    /// 1 を足して回す。
    Increment,
    /// 1 を引いて回す。
    Decrement,
}

impl StencilOp {
    /// 番号 `code` (D3DSTENCILOP) の変え方。
    ///
    /// # 契約
    /// - 拒む: 1 から 8 でなければ `None`
    /// - 後: 番号の変え方 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    #[must_use]
    pub const fn of(code: u32) -> Option<Self> {
        Some(match code {
            1 => StencilOp::Keep,
            2 => StencilOp::Zero,
            3 => StencilOp::Replace,
            4 => StencilOp::IncrementClamped,
            5 => StencilOp::DecrementClamped,
            6 => StencilOp::Invert,
            7 => StencilOp::Increment,
            8 => StencilOp::Decrement,
            _ => return None,
        })
    }

    /// 値 `value` の変えた後の値。`reference` は比べる値。
    ///
    /// # 契約
    /// - 後: 変え方の式の値 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    pub(super) const fn value(self, value: u8, reference: u8) -> u8 {
        match self {
            StencilOp::Keep => value,
            StencilOp::Zero => 0,
            StencilOp::Replace => reference,
            StencilOp::IncrementClamped => value.saturating_add(1),
            StencilOp::DecrementClamped => value.saturating_sub(1),
            StencilOp::Invert => !value,
            StencilOp::Increment => value.wrapping_add(1),
            StencilOp::Decrement => value.wrapping_sub(1),
        }
    }
}

/// ステンシルの試験。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stencil {
    /// 比べ方。
    pub compare: Compare,
    /// 比べる値。
    pub reference: u8,
    /// 比べる桁。
    pub mask: u8,
    /// 書く桁。
    pub write: u8,
    /// 試験に落ちた、深度に落ちた、どちらも通ったときの変え方。
    pub then: [StencilOp; 3],
}

impl Stencil {
    /// 格納の値 `old` の画素の答え。`near` は深度の試験の答え。
    ///
    /// # 契約
    /// - 後: 通るのは両方の試験に通ったときだけで、値は答えに合わせた変え方を書く桁にだけ入れたもの @kani(stencil_keeps_the_unwritten_bits)
    pub(crate) fn applied(self, old: u8, near: bool) -> (bool, u8) {
        let Stencil { compare, reference, mask, write, then: [fail, hidden, pass] } = self;
        let kept = compare.holds(reference & mask, old & mask);
        let change = match (kept, near) {
            (false, _) => fail,
            (true, false) => hidden,
            (true, true) => pass,
        };
        (kept && near, (old & !write) | (change.value(old, reference) & write))
    }
}

/// 深度の試験。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Depth {
    /// 比べ方。
    pub compare: Compare,
    /// 通った画素の深度を書くか。
    pub write: bool,
}

/// アルファの試験。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AlphaTest {
    /// 比べ方。
    pub compare: Compare,
    /// 比べる値。
    pub reference: u8,
}
