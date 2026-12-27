//! 短い転送の続きを、一つの転送の答えへ合わせる計算。

use kome::IoOutcome;

#[cfg(test)]
mod tests;

/// 転送の向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flow {
    /// ホストから読む。内容は答えが運ぶ。
    Read,
    /// ホストへ書くか、長さを変える。答えは内容を持たない。
    Write,
}

/// 一つの要求が終わったときの答え。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ended {
    /// 結果。運んだ量は要求の初めから数える。
    pub outcome: IoOutcome,
    /// 読んだ内容。
    pub data: Vec<u8>,
}

/// 続きを合わせている途中。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Joined {
    flow: Flow,
    moved: u64,
    data: Vec<u8>,
}

/// 続きを一つ合わせた後。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// 次の続きを合わせられる。
    More(Joined),
    /// これより後の続きは合わせない。
    Last(Ended),
}

impl Joined {
    /// まだ何も運んでいない。
    ///
    /// # 契約
    /// - 後: 運んだ量は 0、内容は空 @test(joining_the_pieces_is_the_whole_transfer)
    #[must_use]
    pub const fn new(flow: Flow) -> Joined {
        Joined { flow, moved: 0, data: Vec::new() }
    }

    /// 運んだバイト数。次の続きはここから始まる。
    ///
    /// # 契約
    /// - 後: 合わせた続きの運んだ量の和 @test(joining_the_pieces_is_the_whole_transfer)
    #[must_use]
    pub const fn moved(&self) -> u64 {
        self.moved
    }

    /// 続きの答え `piece` を合わせる。
    ///
    /// # 契約
    /// - 拒む: 運んだ量の和が u64 を超えるか、読んだ内容が運んだ量に足りないか、書き込みの終端が内容を持てば `None` @test(a_piece_that_does_not_fit_is_refused)
    /// - 後: 進まなかった続き (0 バイトの完了・失敗・取消) で終わり、それまでの和と内容を答える @test(joining_the_pieces_is_the_whole_transfer)
    #[must_use]
    pub fn join(mut self, piece: &Ended) -> Option<Step> {
        match piece.outcome {
            IoOutcome::Done { transferred: 0 } => Some(Step::Last(self.end())),
            IoOutcome::Done { transferred } => {
                match self.flow {
                    Flow::Read => self.data.extend_from_slice(piece.data.get(..usize::try_from(transferred).ok()?)?),
                    Flow::Write if piece.data.is_empty() => {}
                    Flow::Write => return None,
                }
                self.moved = self.moved.checked_add(transferred)?;
                Some(Step::More(self))
            }
            IoOutcome::Failed { error, transferred } => {
                self.data.extend_from_slice(&piece.data);
                let transferred = self.moved.checked_add(transferred)?;
                Some(Step::Last(Ended { outcome: IoOutcome::Failed { error, transferred }, data: self.data }))
            }
            IoOutcome::Cancelled { transferred } => {
                self.data.extend_from_slice(&piece.data);
                let transferred = self.moved.checked_add(transferred)?;
                Some(Step::Last(Ended { outcome: IoOutcome::Cancelled { transferred }, data: self.data }))
            }
        }
    }

    /// 続きが尽きたときの答え。
    ///
    /// # 契約
    /// - 後: 完了。運んだ量と内容は合わせた続きの和 @test(joining_the_pieces_is_the_whole_transfer)
    #[must_use]
    pub fn end(self) -> Ended {
        Ended { outcome: IoOutcome::Done { transferred: self.moved }, data: self.data }
    }
}
