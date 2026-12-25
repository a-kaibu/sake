//! 声が送り先へ混ぜる時の音量の移り変わり。
//!
//! 掛けた数は、音量か行列を頼んだ時に作る。声は番を終える時に、一番後に届いたものを使い始め、前の拍の値から 1 ミリ秒の間に真っすぐ
//! 変える (guest/xaudiomix.golden)。

use sake_save::Save;

/// 一つの送りの、混ぜる音量の移り変わり。
#[derive(Clone, Debug, Default, PartialEq, Save)]
pub struct Blend {
    /// 声の次の番の終わりから使う音量。
    #[save(1)]
    waiting: Option<Vec<f32>>,
    /// 使っている音量。まだ番の来ていない声なら `None`。
    #[save(2)]
    used: Option<Vec<f32>>,
    /// 前の拍で使った音量。
    #[save(3)]
    before: Option<Vec<f32>>,
}

impl Blend {
    /// 作ったばかりの送りの、初めの音量。
    pub(crate) const fn first(gains: Option<Vec<f32>>) -> Blend {
        Blend { waiting: gains, used: None, before: None }
    }

    /// 次に使う音量を置く。前に置いた音量は使われない。
    pub(crate) fn ask(&mut self, gains: Vec<f32>) {
        self.waiting = Some(gains);
    }

    /// 声の番を終える: 置いてある音量を使い始め、それまでの音量から変わる。
    pub(crate) fn pass(&mut self) {
        self.before.clone_from(&self.used);
        if self.waiting.is_some() {
            self.used = self.waiting.take();
        }
    }

    /// 前の拍の音量から使っている音量へ `part` だけ進んだ音量と、まだ変わっている途中か。使う音量がまだ無ければ `None`。
    pub(crate) fn at(&self, part: f32) -> Option<(Vec<f32>, bool)> {
        let used = self.used.as_ref()?;
        match self.before.as_ref().filter(|before| part < 1.0 && *before != used) {
            Some(before) => Some((before.iter().zip(used).map(|(before, used)| before + (used - before) * part).collect(), true)),
            None => Some((used.clone(), false)),
        }
    }
}
