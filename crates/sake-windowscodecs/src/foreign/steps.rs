//! 途中の呼び出しの状態。

use super::*;

/// 源を呼んだ後の続き。
#[derive(Clone, Debug, Save)]
pub enum Step {
    /// 形式の変換器の初期化か写し。
    Convert(convert::Step),
    /// 源からビットマップを作る。
    Create(create::Next),
    /// 源の色からパレットを選ぶ。
    Sample(sample::Next, Option<convert::Resume>),
}
