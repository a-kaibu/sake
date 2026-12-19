//! ole32 の関数と、その状態。

pub mod cases;
pub(super) mod coinit;
pub mod com;
pub(super) mod stream;
mod needs;

#[cfg(kani)]
mod proofs;

/// ole32 の状態 (プロセスの [`crate::win::Windows`] の一部)。
#[derive(Debug, Default)]
pub struct Ole32 {
    /// スレッドごとの COM の初期化の回数。
    pub(in crate::win) co_init: coinit::Com,
    /// HGLOBAL の上の流れ。
    pub(in crate::win) streams: stream::Streams,
    /// COM のオブジェクトの領域。
    pub(in crate::win) com: com::Com,
}

impl crate::win::ctx::DllState for Ole32 {
    fn split(win: &mut crate::win::Windows) -> (&mut Self, &mut crate::win::Core) {
        (&mut win.ole32, &mut win.core)
    }

    fn of(win: &crate::win::Windows) -> &Self {
        &win.ole32
    }
}
