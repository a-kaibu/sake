//! 一回の処理が外へ知らせることと、次にすること。

use crate::mix::Piece;
use crate::rack::Job;
use crate::units::{Context, SampleData};
use crate::voice::{Listener, VoiceId};

/// 知らせ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notice {
    /// IXAudio2EngineCallback::OnProcessingPassStart。
    PassOpens,
    /// IXAudio2EngineCallback::OnProcessingPassEnd。
    PassCloses,
    /// OnVoiceProcessingPassStart (足りないバイトの数)。
    VoiceOpens(u32),
    /// OnVoiceProcessingPassEnd。
    VoiceCloses,
    /// OnStreamEnd。
    StreamEnd,
    /// OnBufferStart。
    BufferStart(Context),
    /// OnBufferEnd。
    BufferEnd(Context),
    /// OnLoopEnd。
    LoopEnd(Context),
}

impl Notice {
    /// 受け手の関数の表の欄。
    #[must_use]
    pub const fn slot(self) -> u32 {
        match self {
            Notice::PassOpens | Notice::VoiceOpens(_) => 0,
            Notice::PassCloses | Notice::VoiceCloses => 1,
            Notice::StreamEnd => 2,
            Notice::BufferStart(_) => 3,
            Notice::BufferEnd(_) => 4,
            Notice::LoopEnd(_) => 5,
        }
    }

    /// 手続きに渡す、受け手の後の引数。
    #[must_use]
    pub const fn value(self) -> Option<u32> {
        match self {
            Notice::VoiceOpens(bytes) => Some(bytes),
            Notice::BufferStart(context) | Notice::BufferEnd(context) | Notice::LoopEnd(context) => Some(context.0),
            Notice::PassOpens | Notice::PassCloses | Notice::VoiceCloses | Notice::StreamEnd => None,
        }
    }
}

/// 受け手への一つの知らせ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tell {
    /// 受け手。
    pub listener: Listener,
    /// 知らせ。
    pub notice: Notice,
}

/// 呼ぶ側のすること。
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// 受け手の手続きを呼ぶ。
    Tell(Tell),
    /// ゲストのバイトを読んで、[`Engine::took`] に渡す。
    Read {
        /// 読む声。
        voice: VoiceId,
        /// 読み始める番地。
        at: SampleData,
        /// 読むバイトの数。
        bytes: u32,
    },
    /// 効果に音を通して、結果を [`Engine::processed`] に渡す。
    Effect(Job),
    /// この拍で使った標本を鳴らす。
    Play(Vec<Piece>),
    /// 拍は終わった。
    Rest,
}
