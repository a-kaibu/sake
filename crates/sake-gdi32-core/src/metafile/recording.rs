//! 開いているメタファイルの DC の中身。

use sake_save::Save;

use super::{Drawing, Format, Heading};

/// 開いているメタファイルの DC の中身。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Recording {
    /// CreateMetaFile の DC。
    Windows(Drawing),
    /// CreateEnhMetaFile の DC。
    Enhanced(Drawing, Heading),
}

impl Recording {
    /// 形。
    #[must_use]
    pub const fn format(&self) -> Format {
        match self {
            Self::Windows(_) => Format::Windows,
            Self::Enhanced(..) => Format::Enhanced,
        }
    }

    /// 記録。
    pub const fn drawing_mut(&mut self) -> &mut Drawing {
        match self {
            Self::Windows(drawing) | Self::Enhanced(drawing, _) => drawing,
        }
    }

    /// 閉じてできるバイト列。
    #[must_use]
    pub fn bytes(&self) -> Vec<u8> {
        match self {
            Self::Windows(drawing) => drawing.windows_bytes(),
            Self::Enhanced(drawing, heading) => drawing.enhanced_bytes(heading),
        }
    }
}
