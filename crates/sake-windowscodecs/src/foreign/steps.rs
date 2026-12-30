//! 途中の呼び出しの状態。

use super::*;

/// 源を呼んだ後の続き。
#[derive(Clone, Copy, Debug, Save)]
pub enum Step {
    /// 形式の変換器の初期化か写し。
    Convert(convert::Step),
    /// 源からビットマップを作る。
    Create(create::Step),
    /// 源の色からパレットを選ぶ。
    Sample(sample::Step),
    /// ゲストの作った源の上の大きさの変換。
    Scale(scale::Step),
    /// 向きを変えた写しを持つ源の上の向きの変換。
    Direct(direct::Step),
}
