//! 変換の途中の状態。

use super::*;

/// 初期化の引数。
#[derive(Clone, Copy, Debug, Save)]
pub struct Init {
    /// 変換器。
    #[save(1)]
    pub(super) this: u32,
    /// 源。
    #[save(2)]
    pub(super) source: u32,
    /// 頼まれた形式の GUID の番地。
    #[save(3)]
    pub(super) format: Va,
    /// 他の引数。
    #[save(4)]
    pub(super) asked: Asked,
    /// 源の色から選ぶパレットを入れる物 (源の色を読まなければ 0)。
    #[save(5, absent = 0)]
    pub(super) chosen: u32,
}

/// 源の色を読み終えた後で、変換器の初期化を続けるもの。
#[derive(Clone, Copy, Debug, Save)]
pub struct Resume {
    /// 引数。
    #[save(1)]
    pub(super) init: Init,
    /// 大きさ。
    #[save(2)]
    pub(super) size: Size,
    /// 始めの形式。
    #[save(3)]
    pub(super) first: Format,
    /// 頼まれた形式。
    #[save(4)]
    pub(super) to: Format,
    /// 透明な黒を足すか ([`converter::clears`])。
    #[save(5)]
    pub(super) clear: bool,
}

/// 変換を決めた後で、もう一度聞くもの。
#[derive(Clone, Copy, Debug, Save)]
pub struct Plan {
    /// 引数。
    #[save(1)]
    pub(super) init: Init,
    /// 頼まれた形式。
    #[save(2)]
    pub(super) to: Format,
}

/// 写しの途中。
#[derive(Clone, Copy, Debug, Save)]
pub struct Run {
    /// 変換器。
    #[save(1)]
    pub(super) this: u32,
    /// 呼んだ側の矩形の位置。
    #[save(2)]
    pub(super) at: (u32, u32),
    /// 呼んだ側の矩形の幅。
    #[save(3)]
    pub(super) width: u32,
    /// 呼んだ側の置き場。
    #[save(4)]
    pub(super) out: u32,
    /// 呼んだ側の行の幅。
    #[save(5)]
    pub(super) stride: u32,
    /// 源の 1 行の置き場のブロック。
    #[save(6)]
    pub(super) block: u32,
    /// 源の行の幅。
    #[save(7)]
    pub(super) row: u32,
    /// 次に読む行。
    #[save(8)]
    pub(super) down: u32,
    /// 残りの行の数。
    #[save(9)]
    pub(super) left: u32,
    /// 源が WIC のビットマップかゲームの流れの PNG の絵か。前の行と頼んだ行をそれぞれ一度の CopyPixels で読む。
    #[save(10, absent = false)]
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
    #[save(1)]
    Transform(#[save(1)] Init),
    /// 始めの形式を聞いた。
    #[save(2)]
    Format(#[save(1)] Init),
    /// 始めの大きさを聞いた。
    #[save(3)]
    Size(
        #[save(1)] Init,
        /// 始めの形式。
        #[save(2)]
        Format,
    ),
    /// 変換の元のインターフェイスを尋ねた。
    #[save(4)]
    Bitmap(
        #[save(1)] Init,
        /// 始めの形式。
        #[save(2)]
        Format,
        /// 頼まれた形式。
        #[save(3)]
        Format,
    ),
    /// 変換の元の形式を聞いた。
    #[save(5)]
    Again(#[save(1)] Plan),
    /// 変換の元の大きさを聞いた。
    #[save(6)]
    Sized(
        #[save(1)] Plan,
        /// 変換の元の形式。
        #[save(2)]
        Format,
    ),
    /// 索引の源のパレットを聞いた。
    #[save(7)]
    Palette {
        /// 変換。
        #[save(1)]
        plan: Plan,
        /// 変換の元の形式。
        #[save(2)]
        from: Format,
        /// 大きさ。
        #[save(3)]
        size: Size,
        /// 源に渡したパレットの物。
        #[save(4)]
        palette: u32,
    },
    /// 源の 1 行を読んだ。
    #[save(8)]
    Row(#[save(1)] Run),
    /// 透明な色を含むパレットを選ぶ前に、形式を聞いた。
    #[save(9)]
    Clear(
        #[save(1)] Init,
        /// 始めの形式。
        #[save(2)]
        Format,
        /// 頼まれた形式。
        #[save(3)]
        Format,
    ),
    /// CMYK の源の形式を聞いた。
    #[save(10)]
    Inked(
        #[save(1)] Init,
        /// 頼まれた形式。
        #[save(2)]
        Format,
    ),
    /// CMYK の源の大きさを聞いた。
    #[save(11)]
    Measured(
        #[save(1)] Init,
        /// 聞き直した形式。
        #[save(2)]
        Format,
        /// 頼まれた形式。
        #[save(3)]
        Format,
    ),
    /// CMYK の源に IWICBitmapSourceTransform を尋ねた。
    #[save(12)]
    Turned(#[save(1)] Resume),
}
