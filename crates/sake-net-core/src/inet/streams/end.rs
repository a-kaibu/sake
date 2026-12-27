//! 接続の一つの端と、届き方の型。

use sake_save::Save;
use std::collections::VecDeque;
use crate::local::Shut;

/// 相手の様子。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub(super) enum Fate {
    /// つながっている。
    #[default]
    #[save(1)]
    Open,
    /// 相手は閉じた。次の送りは成功し、切れる。
    #[save(2)]
    Left,
    /// 切れて、知らせていない失敗がある。
    #[save(3)]
    Reset,
    /// 閉じた相手への送りで切れて、知らせていない失敗がある。
    #[save(4)]
    Piped,
    /// 切れた。
    #[save(5)]
    Broken,
}

/// 流れの片方。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub(super) struct End {
    #[save(1)]
    pub(super) peer: u64,
    #[save(2)]
    pub(super) inbox: VecDeque<u8>,
    /// 自分で閉じた向き。
    #[save(3)]
    pub(super) shut: Shut,
    /// 相手の送りが終わった (FIN を受けた)。
    #[save(4)]
    pub(super) finished: bool,
    /// 相手より先に、自分の送りを終えた。
    #[save(5)]
    pub(super) first: bool,
    /// 終わりを読んだ。
    #[save(6)]
    pub(super) seen: bool,
    #[save(7)]
    pub(super) fate: Fate,
}

impl End {
    /// 読む側が終わりに達しうるか。
    pub(super) const fn over(&self) -> bool {
        self.finished || self.shut.read
    }

    /// TCP の状態が閉じたか。
    pub(super) const fn closed(&self) -> bool {
        matches!(self.fate, Fate::Reset | Fate::Piped | Fate::Broken) || (self.finished && self.shut.write)
    }
}

/// 表に並ぶ接続の段階。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// どちらも送れる。
    Established,
    /// 自分の送りを終え、相手の終わりを待っている。
    FinWait2,
    /// 相手の終わりが届き、自分はまだ送れる。
    CloseWait,
}

/// 閉じた知らせが相手へ届いたもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arrived {
    /// 終わり (FIN)。
    End,
    /// 切断 (RST)。
    Reset,
}

/// ソケットを閉じた結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Parting {
    /// 先に閉じた側なので、番地と port が残る。
    pub lingers: bool,
    /// 相手の終わりが先に届いていた。
    pub finished: bool,
    /// 相手と、届いたもの。
    pub told: (u64, Arrived),
}
