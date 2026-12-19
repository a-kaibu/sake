//! version の関数と、その状態。

pub mod cases;
pub(super) mod fileversion;
mod needs;

/// version の状態 (プロセスの [`crate::win::Windows`] の一部)。version の関数は自分の状態を持たず、触れるのはプロセスの核と
/// 他の DLL への口 (`needs.rs`) だけであることを、空の型で表す。
#[derive(Debug, Default)]
pub struct Version;

impl crate::win::ctx::DllState for Version {
    fn split(win: &mut crate::win::Windows) -> (&mut Self, &mut crate::win::Core) {
        (&mut win.version, &mut win.core)
    }

    fn of(win: &crate::win::Windows) -> &Self {
        &win.version
    }
}
