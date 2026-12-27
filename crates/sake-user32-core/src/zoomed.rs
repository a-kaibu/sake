//! 最大化したウィンドウの長方形。

use sake_geom::Rect;

/// ウィンドウの枠の縁の幅 (画素)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Frame(pub i32);

/// 作業の領域 `work` に最大化した、枠の縁の幅が `frame` のウィンドウの長方形: 縁の分だけ四辺を外へ出す (Windows 実機
/// guest/showmax.golden)。
///
/// # 契約
/// - 後: 左上は縁の幅だけ外、右下も縁の幅だけ外 (32 ビットの端で止まる) @test(a_zoomed_window_covers_the_work_area_by_its_frame)
#[must_use]
pub const fn zoomed(work: Rect<i32>, frame: Frame) -> Rect<i32> {
    Rect { left: work.left.saturating_sub(frame.0), top: work.top.saturating_sub(frame.0), right: work.right.saturating_add(frame.0), bottom: work.bottom.saturating_add(frame.0) }
}

#[cfg(test)]
mod tests;
