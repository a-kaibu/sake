//! Present の矩形が指す、裏の面の区間と窓の区間。実機は guest/d3d9present.golden。

use crate::common::stretching::{Axis, Presented, Rounding, Span, clip};

/// 裏の面の矩形を窓の矩形へ出すときの写し方。矩形が空か逆向き、または切ると何も残らないなら `None` (何も出さない)。
///
/// # 契約
/// - 後: 窓からはみ出る分を切り、次に裏の面からはみ出る分を切る。相手の端は切った割合だけ動かし、0 から遠い方へ丸める。窓の矩形がはみ出していれば、
///   終わりの端は裏の面の端を元の矩形の比で写した位置 (切り捨て) を越えず、裏の面の区間は、残った窓の区間を元の矩形の比で戻した位置 (切り上げ) @test(tests::clipped_rects_match_windows) @test(sake::guests d3d9present::the_default_host_matches_windows)
#[must_use]
pub fn placed(presented: Presented) -> Option<(Axis, Axis)> {
    let (across, down) = presented.axes();
    Some((axis(across, presented.surface.width, presented.client.width)?, axis(down, presented.surface.height, presented.client.height)?))
}

/// 一本の軸を、裏の面の長さ `surface` と窓の長さ `client` に収める。
fn axis(Axis { from, to }: Axis, surface: u32, client: u32) -> Option<Axis> {
    if from.is_empty() {
        return None;
    }
    let client = i64::from(client);
    let (shown, moved) = clip(to, from, client, Rounding::Position)?;
    let (held, shown) = clip(moved, shown, i64::from(surface), Rounding::Position)?;
    if to.start >= 0 && to.end <= client {
        return Some(Axis { from: held, to: shown });
    }
    let shown = within_surface(shown, to, from, i64::from(surface))?;
    Some(Axis { from: back(shown, to, from)?, to: shown })
}

/// 窓の区間 `shown` のうち、裏の面の終わり `surface` を写した位置 (切り捨て) より前。裏の面の区間 `from` がそこまでなら `shown` のまま。
fn within_surface(shown: Span, to: Span, from: Span, surface: i64) -> Option<Span> {
    if from.end <= surface {
        return Some(shown);
    }
    let offset = i128::from(surface.saturating_sub(from.start)).checked_mul(i128::from(to.len()))?;
    let edge = i128::from(to.start).checked_add(offset.checked_div_euclid(i128::from(from.len()))?)?;
    let held = Span { start: shown.start, end: shown.end.min(i64::try_from(edge).ok()?) };
    (!held.is_empty()).then_some(held)
}

/// 窓の区間 `shown` に当たる裏の面の区間。`to` と `from` は切る前の窓と裏の面の区間。
fn back(shown: Span, to: Span, from: Span) -> Option<Span> {
    let place = |at: i64| {
        let offset = i128::from(at.saturating_sub(to.start)).checked_mul(i128::from(from.len()))?;
        let length = i128::from(to.len());
        let up = offset.checked_add(length.checked_sub(1)?)?.checked_div(length)?;
        i64::try_from(i128::from(from.start).checked_add(up)?).ok()
    };
    let span = Span { start: place(shown.start)?, end: place(shown.end)? };
    (!span.is_empty()).then_some(span)
}

#[cfg(test)]
mod tests;
