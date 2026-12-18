//! oleaut32 の関数と、その状態。

pub(super) mod picture;

/// oleaut32 の状態 (プロセスの [`crate::win::Windows`] の一部)。
#[derive(Debug, Default)]
pub struct Oleaut32 {
    pub(in crate::win) pictures: picture::Pictures,
}
