//! advapi32 の関数と、その状態。

pub mod cases;
pub(super) mod registry;

/// advapi32 の状態 (プロセスの [`crate::win::Windows`] の一部)。
#[derive(Debug, Default)]
pub struct Advapi32 {
    /// レジストリ。
    pub(in crate::win) registry: registry::Registry,
}

impl crate::win::ctx::DllState for Advapi32 {
    fn split(win: &mut crate::win::Windows) -> (&mut Self, &mut crate::win::Core) {
        (&mut win.advapi32, &mut win.core)
    }

    fn of(win: &crate::win::Windows) -> &Self {
        &win.advapi32
    }
}
