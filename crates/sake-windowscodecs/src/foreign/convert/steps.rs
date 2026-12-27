//! 変換の途中の状態。

use super::*;

/// 初期化の引数。
#[derive(Clone, Copy, Debug, Save)]
pub struct Init {
    /// 変換器。
    pub(super) this: u32,
    /// 源。
    pub(super) source: u32,
    /// 頼まれた形式の GUID の番地。
    pub(super) format: Va,
    /// 他の引数。
    pub(super) asked: Asked,
    /// 源の色から選ぶパレットを入れる物 (源の色を読まなければ 0)。
    pub(super) chosen: u32,
}

/// 源の色を読み終えた後で、変換器の初期化を続けるもの。
#[derive(Clone, Copy, Debug, Save)]
pub struct Resume {
    /// 引数。
    pub(super) init: Init,
    /// 大きさ。
    pub(super) size: Size,
    /// 始めの形式。
    pub(super) first: Format,
    /// 頼まれた形式。
    pub(super) to: Format,
    /// 透明な黒を足すか ([`converter::clears`])。
    pub(super) clear: bool,
}

/// 変換を決めた後で、もう一度聞くもの。
#[derive(Clone, Copy, Debug, Save)]
pub struct Plan {
    /// 引数。
    pub(super) init: Init,
    /// 頼まれた形式。
    pub(super) to: Format,
}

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
#[derive(Clone, Copy, Debug, Save)]
pub enum Step {
    /// IWICBitmapSourceTransform を尋ねた。
    Transform(Init),
    /// 始めの形式を聞いた。
    Format(Init),
    /// 始めの大きさを聞いた。
    Size(
        Init,
        /// 始めの形式。
        Format,
    ),
    /// 変換の元のインターフェイスを尋ねた。
    Bitmap(
        Init,
        /// 始めの形式。
        Format,
        /// 頼まれた形式。
        Format,
    ),
    /// 変換の元の形式を聞いた。
    Again(Plan),
    /// 変換の元の大きさを聞いた。
    Sized(
        Plan,
        /// 変換の元の形式。
        Format,
    ),
    /// 索引の源のパレットを聞いた。
    Palette {
        /// 変換。
        plan: Plan,
        /// 変換の元の形式。
        from: Format,
        /// 大きさ。
        size: Size,
        /// 源に渡したパレットの物。
        palette: u32,
    },
    /// 源の 1 行を読んだ。
    Row(Run),
    /// 透明な色を含むパレットを選ぶ前に、形式を聞いた。
    Clear(
        Init,
        /// 始めの形式。
        Format,
        /// 頼まれた形式。
        Format,
    ),
    /// CMYK の源の形式を聞いた。
    Inked(
        Init,
        /// 頼まれた形式。
        Format,
    ),
    /// CMYK の源の大きさを聞いた。
    Measured(
        Init,
        /// 聞き直した形式。
        Format,
        /// 頼まれた形式。
        Format,
    ),
    /// CMYK の源に IWICBitmapSourceTransform を尋ねた。
    Turned(Resume),
}
