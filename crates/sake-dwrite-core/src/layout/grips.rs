//! 文字のレイアウトの書式の範囲が持つ参照: 書体の集まりと、ゲストの描画の効果と行の中のオブジェクト。
//!
//! Windows 実機 (guest/dwlayobj.golden・dwlayheld.golden) の参照の数の規則: 範囲の書式を初めて変えたときから、書式の同じ範囲の一つごとに、
//! 持つものそれぞれの参照が一つある (それまでは形式の集まりの一つだけ)。

use super::state::{Layout, Style};

/// 範囲の持つ参照の一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grip {
    /// 書体の集まり。
    Collection(u32),
    /// ゲストのオブジェクト。
    Guest(u32),
}

/// 書式の範囲 `layout` の持つ参照の全て (範囲の順)。
///
/// # 契約
/// - 後: 書式をまだ変えていなければ空。他は範囲ごとの、NULL でない集まり・効果・行の中のオブジェクト @test(sake::guests dwlayheld::the_default_host_matches_windows)
#[must_use]
pub fn gripped(layout: &Layout) -> Vec<Grip> {
    let mut grips = Vec::new();
    if !layout.parted {
        return grips;
    }
    for span in layout.styles.all() {
        let Style { collection, effect, inline, .. } = span.value;
        for grip in [Grip::Collection(*collection), Grip::Guest(*effect), Grip::Guest(*inline)] {
            if !matches!(grip, Grip::Collection(0) | Grip::Guest(0)) {
                grips.push(grip);
            }
        }
    }
    grips
}

/// 最後の参照を放すレイアウト `layout` の持つ参照の全て: 書式の範囲の参照と、印と、測った寸法と共に持つ参照。
///
/// # 契約
/// - 後: [`gripped`] に、NULL でない印と [`Layout::held`] を足した並び @test(sake::guests dwinline::the_default_host_matches_windows)
#[must_use]
pub fn released_grips(layout: &Layout) -> Vec<Grip> {
    let mut grips = gripped(layout);
    let sign = (layout.format.sign != 0).then_some(layout.format.sign);
    grips.extend(sign.into_iter().chain(layout.held.iter().copied()).map(Grip::Guest));
    grips
}

/// 参照の並び `before` に無く `after` に在るもの (重なりは数で比べる)。
///
/// # 契約
/// - 後: 並び `after` の順の、`before` の同じものと一つずつ組になった後の残り @kani(dwrite_layout_grips)
#[must_use]
pub fn gained(before: &[Grip], after: &[Grip]) -> Vec<Grip> {
    let mut paired = before.to_vec();
    let mut left = Vec::new();
    for grip in after {
        match paired.iter().position(|known| known == grip) {
            Some(at) => {
                paired.swap_remove(at);
            }
            None => left.push(*grip),
        }
    }
    left
}
