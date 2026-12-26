//! 試験で共に使う部品。

use crate::menu::Widen;

/// バイトの値をそのまま符号にする。
pub(crate) struct Latin;

impl Widen for Latin {
    fn widen(&self, text: &[u8]) -> Option<Vec<u16>> {
        Some(text.iter().map(|byte| u16::from(*byte)).collect())
    }
}
