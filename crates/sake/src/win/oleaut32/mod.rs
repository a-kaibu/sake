//! oleaut32 の関数と、その状態。

pub mod cases;
mod needs;
pub(super) mod picture;

/// oleaut32 の状態 (プロセスの [`crate::win::Windows`] の一部)。
#[derive(Debug, Default)]
pub struct Oleaut32 {
    pub(in crate::win) pictures: picture::Pictures,
}

impl crate::win::ctx::DllState for Oleaut32 {
    fn split(win: &mut crate::win::Windows) -> (&mut Self, &mut crate::win::Core) {
        (&mut win.oleaut32, &mut win.core)
    }

    fn of(win: &crate::win::Windows) -> &Self {
        &win.oleaut32
    }
}
