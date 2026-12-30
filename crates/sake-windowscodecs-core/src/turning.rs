//! 切り抜き (IWICBitmapClipper) と向きの変換 (IWICBitmapFlipRotator) の状態。

use sake_image::{Rect, Turn};
use sake_save::Save;

use crate::holds::Kind;
use crate::refusal::Refusal;

pub mod calls;
pub mod rotating;
#[cfg(test)]
mod tests;

/// 初期化した切り抜き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Clipper {
    /// 源。
    pub source: u32,
    /// 源の中の矩形。
    pub rect: Rect,
}

/// 初期化した向きの変換。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Turner {
    /// 源。
    pub source: u32,
    /// 源の種類。
    pub kind: Kind,
    /// 向き。
    pub turn: Turn,
}

/// 向きの変換の状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Turning {
    /// 初期化の前。
    New,
    /// 初期化を断った。源への参照を一つ持ったまま。
    Refused(u32),
    /// 初期化した。
    Ready(Turner),
}

impl Turning {
    /// 初期化した変換。
    ///
    /// # Errors
    ///
    /// 初期化の前と、断った後は `NotInitialized`。
    ///
    /// # 契約
    /// - 後: `Ready` だけが変換を返す @test(sake_windowscodecs_core::turning::tests::only_a_ready_turner_turns)
    pub const fn ready(&self) -> Result<&Turner, Refusal> {
        match self {
            Turning::New | Turning::Refused(_) => Err(Refusal::NotInitialized),
            Turning::Ready(turner) => Ok(turner),
        }
    }

    /// 持っている参照の相手。
    ///
    /// # 契約
    /// - 後: 断った後は源を一つ、初期化した後は [`Turner::holds`] @test(sake_windowscodecs_core::turning::tests::only_a_ready_turner_turns)
    #[must_use]
    pub fn holds(self) -> Vec<u32> {
        match self {
            Turning::New => Vec::new(),
            Turning::Refused(source) => vec![source],
            Turning::Ready(turner) => turner.holds(),
        }
    }
}

impl Turner {
    /// 持っている参照の相手。
    ///
    /// # 契約
    /// - 後: 源を [`Kind::turner_holds`] の数だけ @test(sake_windowscodecs_core::turning::tests::only_a_ready_turner_turns) @test(sake::guests wicconvert::the_default_host_matches_windows)
    #[must_use]
    pub fn holds(self) -> Vec<u32> {
        vec![self.source; self.kind.turner_holds(self.turn.swaps())]
    }
}
