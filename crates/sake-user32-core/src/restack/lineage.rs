//! 持ち主の持ち主がある組を活性にするとき。三つのウィンドウが一列に持つ形の一番下を活性にする形を Windows 実機
//! (guest/dlgdeep.golden) で測った。三つは持たれるものから順に前にいて、一緒に動く。

use super::{Unmeasured, group};

/// `order` に `holder` の持つウィンドウが `only` の他にあるか。
fn holds_other<W: Copy + PartialEq>(order: &[W], holder: W, only: Option<W>, owner: &impl Fn(W) -> Option<W>) -> bool {
    order.iter().any(|window| Some(*window) != only && owner(*window) == Some(holder))
}

/// `target` を活性にするときに一緒に動く組 (前から)。持ち主の持ち主が無ければ [`group`] の組。
///
/// # Errors
/// `target` が三つの列の一番下でないか、列が枝分かれするか、四つ以上の列なら [`Unmeasured::DeepGroup`]。
// Flux はウィンドウの名前の型引数の繰り返しで内部の誤りになるので、本体は信じる。順の性質は tests の試験で守る。
pub(crate) fn lineage<W: Copy + PartialEq>(order: &[W], target: W, owner: &impl Fn(W) -> Option<W>) -> Result<Vec<W>, Unmeasured> {
    match group(order, target, owner) {
        Err(Unmeasured::DeepGroup) => {}
        other @ (Ok(_) | Err(Unmeasured::GroupBehindWindow | Unmeasured::Unlisted)) => return other,
    }
    let Some(middle) = owner(target) else { return Err(Unmeasured::DeepGroup) };
    let Some(root) = owner(middle) else { return Err(Unmeasured::DeepGroup) };
    if owner(root).is_some() || holds_other(order, root, Some(middle), owner) || holds_other(order, middle, Some(target), owner) || holds_other(order, target, None, owner) {
        return Err(Unmeasured::DeepGroup);
    }
    Ok(vec![target, middle, root])
}
