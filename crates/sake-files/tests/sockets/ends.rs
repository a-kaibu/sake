//! 模型の端と、届く手紙。

use super::*;

/// 名前の持ち方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Claim {
    /// 作られた順の番号を持つファイル。
    Node(usize),
    Hidden,
    /// 受け付けた側は、待ち受けの名前を写すだけで、引かれない。
    Copied,
}

#[derive(Clone, Debug)]
pub(super) struct Letter {
    pub(super) from: usize,
    /// 送り手が閉じたときの名前。
    pub(super) gone: Option<Vec<u8>>,
    pub(super) data: Vec<u8>,
}

/// ソケット一つ。番号は使い回さない。
#[derive(Clone, Debug, Default)]
pub(super) struct End {
    pub(super) closed: bool,
    pub(super) stream: bool,
    pub(super) name: Option<(Vec<u8>, Option<Claim>)>,
    pub(super) listener: Option<(u32, VecDeque<usize>)>,
    pub(super) peer: Option<usize>,
    /// 閉じた相手の名前。
    pub(super) gone: Vec<u8>,
    /// 流れの相手が閉じたか。
    pub(super) hung: bool,
    pub(super) reset: bool,
    pub(super) shut: Shut,
    pub(super) chunks: VecDeque<Vec<u8>>,
    pub(super) letters: VecDeque<Letter>,
}

impl End {
    pub(super) fn shown(&self) -> Vec<u8> {
        self.name.as_ref().map_or_else(Vec::new, |(shown, _)| shown.clone())
    }

    pub(super) fn reset(&mut self) -> Result<(), Refusal> {
        if std::mem::take(&mut self.reset) { Err(Refusal::ConnectionReset) } else { Ok(()) }
    }
}
