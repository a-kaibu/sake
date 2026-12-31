//! 段階のある JPEG の読み順。Windows は最初の写しで流れを終わりの印まで読み、先頭へ戻って、要る行まで読み直す
//! (docs/measured/windowscodecs.md の「ゲストの作った流れの JPEG」)。

use sake_image::{Consumed, Plan, Planned, Reached};
use sake_save::Save;

use super::{Ask, BAD_HEADER, BAD_IMAGE, Pulled, Stream, chunk};

/// 絵の解読の仕方と、段階のある絵の読みの進み。
#[derive(Clone, Debug, Save)]
pub(super) enum Layout {
    /// まだ見分けていない。
    Unseen,
    /// 上から順に解読する。
    Sequential,
    /// 終わりの印まで一度読んでいる。
    Passing,
    /// 段階のある絵。
    Progressive {
        /// 行ごとに要る所。
        plan: Plan,
        /// 一度目に読んだ全体。画素はここから作る。
        file: Vec<u8>,
        /// 一度目の後に先頭へ戻り、まだ読めていない。
        rewound: bool,
    },
    /// 一度目の読みが失敗した。後の写しも断る。
    Broken,
    /// 一度目の後の最初の読みが失敗した。次の写しの画素は測っていない。
    Doubtful,
}

impl Layout {
    /// 流れを呼ばずに断る写しの答え。
    ///
    /// # 契約
    /// - 拒む: 一度目の読みが失敗した絵は BADIMAGE、戻った直後の読みが失敗した絵は `Unmeasured` @test(sake_windowscodecs_core::incoming::scan::tests::progressive::failures_of_a_progressive_picture)
    pub(super) const fn refused(&self) -> Option<Pulled> {
        match self {
            Self::Broken => Some(Pulled::Failed { result: BAD_IMAGE, ready: 0 }),
            Self::Doubtful => Some(Pulled::Unmeasured),
            Self::Unseen | Self::Sequential | Self::Passing | Self::Progressive { .. } => None,
        }
    }

    /// 段階のある絵だけの読みの失敗の答え。他の失敗は上から順の絵と同じ。
    ///
    /// # 契約
    /// - 後: 一度目の失敗は BADIMAGE、戻った直後の失敗は BADHEADER で、次の写しの答えを決める @test(sake_windowscodecs_core::incoming::scan::tests::progressive::failures_of_a_progressive_picture)
    pub(super) fn failed(&mut self) -> Option<Pulled> {
        let (next, result) = match self {
            Self::Passing => (Self::Broken, BAD_IMAGE),
            Self::Progressive { rewound: true, .. } => (Self::Doubtful, BAD_HEADER),
            Self::Unseen | Self::Sequential | Self::Progressive { rewound: false, .. } | Self::Broken | Self::Doubtful => return None,
        };
        *self = next;
        Some(Pulled::Failed { result, ready: 0 })
    }

    /// 読みが届いた。
    ///
    /// # 契約
    /// - 後: 戻った直後ではなくなる @test(sake_windowscodecs_core::incoming::scan::tests::progressive::failures_of_a_progressive_picture)
    pub(super) const fn read(&mut self) {
        if let Self::Progressive { rewound, .. } = self {
            *rewound = false;
        }
    }
}

impl Stream {
    /// 画素を作る中身。段階のある絵は一度目に読んだ全体。
    ///
    /// # 契約
    /// - 後: 上から順の絵は読んだバイト @test(sake_windowscodecs_core::incoming::scan::tests::progressive::a_progressive_picture_is_read_twice)
    #[must_use]
    pub(crate) fn decodable(&self) -> &[u8] {
        match &self.layout {
            Layout::Progressive { file, .. } => file,
            Layout::Unseen | Layout::Sequential | Layout::Passing | Layout::Broken | Layout::Doubtful => &self.bytes,
        }
    }

    /// 写しの行が解読できるか、次の読みを返す。
    ///
    /// # 契約
    /// - 後: 流れが終われば読み足さない @test(sake_windowscodecs_core::incoming::scan::tests::a_file_that_ends_early_is_read_once_more)
    pub(super) fn pump(&mut self) -> Pulled {
        let more = Pulled::Ask(Ask::Read { len: chunk(self.size) });
        match &self.layout {
            Layout::Unseen if Consumed::headed(&self.bytes) == Reached::More && !self.ended => more,
            Layout::Unseen | Layout::Passing => match Plan::of(&self.bytes) {
                Planned::Sequential if matches!(self.layout, Layout::Unseen) => {
                    self.layout = Layout::Sequential;
                    self.pump()
                }
                Planned::More if !self.relayed && !self.ended => {
                    self.layout = Layout::Passing;
                    more
                }
                Planned::Progressive(plan) if !self.relayed => {
                    self.layout = Layout::Progressive { plan, file: core::mem::take(&mut self.bytes), rewound: true };
                    (self.ended, self.moving) = (false, true);
                    Pulled::Ask(Ask::Go { at: 0 })
                }
                Planned::Sequential | Planned::More | Planned::Progressive(_) | Planned::Unmeasured => Pulled::Unmeasured,
            },
            Layout::Progressive { plan, .. } => match plan.advance(self.bytes.len(), self.bottom, self.shrink) {
                Reached::Ready => {
                    self.rows = self.bottom;
                    Pulled::Ready
                }
                Reached::More if !self.ended => more,
                Reached::More | Reached::Unmeasured => Pulled::Unmeasured,
            },
            Layout::Sequential => match self.consumed.advance(&self.bytes, self.ended, self.bottom, self.shrink) {
                Reached::Ready => {
                    self.rows = self.bottom;
                    Pulled::Ready
                }
                Reached::More => more,
                Reached::Unmeasured => Pulled::Unmeasured,
            },
            Layout::Broken => Pulled::Failed { result: BAD_IMAGE, ready: 0 },
            Layout::Doubtful => Pulled::Unmeasured,
        }
    }
}
