//! 細い所の標本の補い方の名前。

/// 細い所で欠ける標本の補い方 (SCANCTRL と SCANTYPE)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dropout {
    /// 補わない (SCANCTRL が切っている大きさ)。
    Off,
    /// SCANTYPE 0: 輪郭の先端も補う。
    WithStubs,
    /// SCANTYPE 1: 輪郭の先端 (両側へ続かない所) は除いて補う。
    WithoutStubs,
    /// SCANTYPE 4: 輪郭の先端も補い、二つの交わりの真ん中に近い方の標本を灯す (半分は左か下)。
    SmartWithStubs,
    /// SCANTYPE 5: [`Dropout::SmartWithStubs`] と同じ標本を、輪郭の先端を除いて補う。
    SmartWithoutStubs,
}
