//! imm32 (IME の入力文脈) の関数と、その状態。

pub mod cases;
pub(super) mod context;
mod needs;
pub(super) mod status;

use std::collections::BTreeMap;

use kome::ThreadId;

use crate::win::user32::Hwnd;

/// imm32 の状態 (プロセスの [`crate::win::Windows`] の一部)。
#[derive(Debug, Default)]
pub struct Imm32 {
    /// スレッドごとの既定の入力文脈 (最初に要ったときに作る)。
    pub(in crate::win) defaults: BTreeMap<ThreadId, u32>,
    /// ImmAssociateContext で付け替えたウィンドウの入力文脈 (0 は外した)。無いウィンドウはスレッドの既定。
    pub(in crate::win) associations: BTreeMap<Hwnd, u32>,
    /// 次に作る既定の入力文脈の番号から [`context::FIRST_CONTEXT`] を引いた数。
    pub(in crate::win) made: u32,
    /// 入力文脈ごとの、書いた状態。無ければ [`status::Status::initial`]。
    pub(in crate::win) statuses: BTreeMap<u32, status::Status>,
}

impl Imm32 {
    /// ウィンドウ `hwnd` の入力文脈を ImmAssociateContext(ウィンドウ, NULL) で外したか (user32 の WM_IME_SETCONTEXT の
    /// 既定の処理は、外したウィンドウには WM_IME_NOTIFY を送らない。Windows 実機 guest/showpopcap.golden)。
    ///
    /// # 契約
    /// - 後: 外して付け直していなければ真 @test(sake::guests showpopcap::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, Hwnd) -> bool)]
    #[must_use]
    pub(in crate::win) fn detached(&self, hwnd: Hwnd) -> bool {
        self.associations.get(&hwnd) == Some(&0)
    }
}

impl crate::win::ctx::DllState for Imm32 {
    fn split(win: &mut crate::win::Windows) -> (&mut Self, &mut crate::win::Core) {
        (&mut win.imm32, &mut win.core)
    }

    fn of(win: &crate::win::Windows) -> &Self {
        &win.imm32
    }
}

/// この DLL の関数の表 ([`crate::win::api::Dll::Imm32`] の [`crate::win::api::Dll::tables`])。win/imm32/ の下の `static APIS` を全て並べる (sake-lint dll-layout)。
pub(in crate::win) static TABLES: [&[crate::win::api::Api]; 2] = [
    &context::APIS,
    &status::APIS,
];

impl crate::win::ctx::SetsLastError for Imm32 {}
