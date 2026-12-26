//! CreateWindowExA の CW_USEDEFAULT の、重なるウィンドウの位置と大きさ。
//!
//! 全て Windows 実機 (guest/cwdefault.golden) で測った。
//! - 既定の大きさは、作業の領域の下から最小化のウィンドウの一段を除いた領域の、幅と高さのそれぞれ 4 分の 3。
//! - 既定の位置は一段ずつ斜めに重ね、既定の大きさのウィンドウがその領域に収まらない段に来たら始めに戻る。始めは同じ位置が
//!   二度続く。
//! - 位置を渡して大きさを既定にすると、次に重ねる位置に置いたウィンドウの右下までになり、次の位置は進まない。
//! - 既定の位置に大きさを渡して画面からはみ出すなら、はみ出す分だけ左と上へ戻す (画面より大きければ左上は 0)。

#[cfg(test)]
mod tests;

use sake_save::Save;

/// CW_USEDEFAULT (引数を i32 と読んだもの)。
pub const DEFAULT: i32 = i32::MIN;
/// 重ねる位置の一段。
const STEP: i32 = 26;
/// 作業の領域の下の、最小化のウィンドウの一段の高さ。
const ICON_ROW: i32 = 28;
/// 画面の座標の下限。位置を渡して縦の位置だけを既定にすると、その値がこれに丸められる。
const LOWEST: i32 = -32768;

/// 幅と高さ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Extent {
    /// 幅。
    pub width: i32,
    /// 高さ。
    pub height: i32,
}

/// 画面の上の位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Corner {
    /// 左。
    pub left: i32,
    /// 上。
    pub top: i32,
}

/// 画面と作業の領域の大きさ (作業の領域の左上は画面の左上)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Area {
    /// 画面。
    pub screen: Extent,
    /// 作業の領域。
    pub work: Extent,
}

impl Area {
    /// 既定の大きさ (幅と高さの 4 分の 3。半分は切り上げる)。
    #[must_use]
    pub fn default_size(self) -> Extent {
        Extent { width: three_quarters(self.work.width), height: three_quarters(self.work.height.saturating_sub(ICON_ROW)) }
    }

    /// `step` 段目 (1 から) に既定の大きさのウィンドウが収まるか。
    fn holds(self, step: u32) -> bool {
        let offset = offset(step);
        let size = self.default_size();
        offset.saturating_add(size.width) <= self.work.width && offset.saturating_add(size.height) <= self.work.height.saturating_sub(ICON_ROW)
    }
}

/// `length` の 4 分の 3 (半分は切り上げる)。
fn three_quarters(length: i32) -> i32 {
    length.max(0).saturating_mul(3).saturating_add(2) / 4
}

/// `step` 段目の位置 (始めの 0 段目は 1 段目と同じ)。
fn offset(step: u32) -> i32 {
    i32::try_from(step.max(1)).map_or(i32::MAX, |step| step.saturating_mul(STEP))
}

/// 次に重ねる段。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Cascade(#[save(1)] u32);

/// CreateWindowExA に渡した位置と大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asked {
    /// 位置。
    pub corner: Corner,
    /// 大きさ。
    pub size: Extent,
}

impl Cascade {
    /// 今の領域 `area` で使う段 (領域が変わって収まらなくなった段は始めに戻す)。
    fn current(self, area: Area) -> u32 {
        if area.holds(self.0) { self.0 } else { 0 }
    }

    /// 既定を含む `asked` の置き場所と、次の段。
    ///
    /// # 契約
    /// - 後: 既定の無い `asked` は変えず、段も変えない
    #[must_use]
    pub fn place(self, area: Area, asked: Asked) -> (Asked, Cascade) {
        let step = self.current(area);
        let next = offset(step);
        let defaulted = area.default_size();
        let Asked { corner, size } = asked;
        if corner.left == DEFAULT {
            let following = step.saturating_add(1);
            let advanced = Cascade(if area.holds(following) { following } else { 0 });
            let size = if size.width == DEFAULT { defaulted } else { size };
            let left = next.min(area.screen.width.saturating_sub(size.width)).max(0);
            let top = next.min(area.screen.height.saturating_sub(size.height)).max(0);
            return (Asked { corner: Corner { left, top }, size }, advanced);
        }
        let corner = Corner { left: corner.left, top: if corner.top == DEFAULT { LOWEST } else { corner.top } };
        let size = if size.width == DEFAULT {
            Extent { width: next.saturating_add(defaulted.width).saturating_sub(corner.left), height: next.saturating_add(defaulted.height).saturating_sub(corner.top) }
        } else {
            size
        };
        (Asked { corner, size }, self)
    }
}
