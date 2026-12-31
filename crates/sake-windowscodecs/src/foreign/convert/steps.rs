//! 写しの途中の状態。

use super::*;

/// 写しの途中。
#[derive(Clone, Copy, Debug, Save)]
pub struct Run {
    /// 変換器。
    pub(super) this: u32,
    /// 呼んだ側の矩形の位置。
    pub(super) at: (u32, u32),
    /// 呼んだ側の矩形の幅。
    pub(super) width: u32,
    /// 呼んだ側の置き場。
    pub(super) out: u32,
    /// 呼んだ側の行の幅。
    pub(super) stride: u32,
    /// 源の 1 行の置き場のブロック。
    pub(super) block: u32,
    /// 源の行の幅。
    pub(super) row: u32,
    /// 次に読む行。
    pub(super) down: u32,
    /// 残りの行の数。
    pub(super) left: u32,
    /// 源が WIC のビットマップかゲームの流れの PNG の絵か。前の行と頼んだ行をそれぞれ一度の CopyPixels で読む。
    pub(super) at_once: bool,
}

impl Run {
    /// 読みの進み。
    pub(super) const fn pull(self) -> Pull {
        Pull { x: self.at.0, y: self.at.1, down: self.down, left: self.left, at_once: self.at_once }
    }
}

/// 源を呼んだ後の続き。
#[derive(Clone, Debug, Save)]
pub enum Step {
    /// 初期化の頼み。
    Init(Next),
    /// 源の 1 行を読んだ。
    Row(Run),
}
