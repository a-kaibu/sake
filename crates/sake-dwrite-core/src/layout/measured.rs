//! 行の中のオブジェクトと切り詰めの印の、測った寸法と折り返せる条件。
//!
//! 決まりは Windows 実機 (guest/dwinline.golden) で測った:
//! - オブジェクトの寸法と条件は、性質を変えるまで覚えて使い回す。失敗した寸法は全て 0、失敗した条件は中立。
//! - 条件の MUST_BREAK (3) は、前後の所で改行と同じに行を終える。MAY_NOT_BREAK (2) は折り返しを消す。他は文字の折り返しのまま。

use sake_save::Save;

/// DWRITE_INLINE_OBJECT_METRICS の語: 幅・高さ・基線の単精度の語と、横向きに描けるかの BOOL。
pub type Words = [u32; 4];

/// IDWriteInlineObject::GetMetrics の仮想関数の番号。
pub const GET_METRICS: u32 = 4;

/// DWRITE_BREAK_CONDITION の MAY_NOT_BREAK。
const MAY_NOT_BREAK: u32 = 2;
/// DWRITE_BREAK_CONDITION の MUST_BREAK。
const MUST_BREAK: u32 = 3;

/// 行の中のオブジェクト一つの測った値。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Item {
    /// オブジェクト。
    pub object: u32,
    /// 寸法。
    pub metrics: Words,
    /// 前と後ろの折り返せる条件。
    pub conditions: [u32; 2],
    /// GetOverhangMetrics の答え (左・上・右・下の単精度の語)。
    pub overhang: Words,
}

/// レイアウトの全てのオブジェクトと印の測った値。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Measured {
    /// オブジェクトごとの値。
    pub items: Vec<Item>,
    /// 切り詰めの印の寸法。
    pub sign: Option<Words>,
    /// 切り詰めの印の GetOverhangMetrics の答え。
    pub sign_overhang: Words,
    /// 求めたはみ出し。性質を変えるまで使う。
    pub overhang: Option<Words>,
}

impl Measured {
    /// オブジェクト `object` の値。測っていなければ `None`。
    #[must_use]
    pub fn item(&self, object: u32) -> Option<&Item> {
        self.items.iter().find(|item| item.object == object)
    }
}

/// 文字の折り返せる (`wraps`) 所に条件 `condition` のオブジェクトの端が来た後の、折り返せるかと、必ず折り返すか。
///
/// # 契約
/// - 後: MUST_BREAK は両方真、MAY_NOT_BREAK は両方偽、他は文字のままで必ず折り返さない @kani(dwrite_break_conditions)
#[must_use]
pub const fn conditioned(wraps: bool, condition: u32) -> (bool, bool) {
    match condition {
        MUST_BREAK => (true, true),
        MAY_NOT_BREAK => (false, false),
        _ => (wraps, false),
    }
}
