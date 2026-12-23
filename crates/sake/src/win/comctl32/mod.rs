//! comctl32 の関数と、その状態。

pub mod cases;
pub(super) mod flat;
pub(super) mod imagelist;
pub(super) mod init;
mod mouse;
mod needs;
pub(super) mod sheet;

/// comctl32 の状態 (プロセスの [`crate::win::Windows`] の一部)。
#[derive(Debug, Default)]
pub struct Comctl32 {
    /// `InitCommonControlsEx` で登録した種類 (ICC_* のビット)。
    pub(super) registered: u32,
    /// 実行ファイルの manifest がコモンコントロール版 6 を求めるか (初めて問われるまで `None`)。
    pub(super) version6: Option<bool>,
    /// 画像の並び (ハンドルごと)。
    lists: std::collections::BTreeMap<u32, imagelist::List>,
    /// 画像の並びを流れから読んだことがあるか (初めて読んだときだけ最後のエラーが 0 になる)。
    listed: bool,
    /// 作ったプロパティシートのページ (ハンドルごと)。
    pages: std::collections::BTreeMap<u32, sheet::SheetPage>,
    /// 版 5.82 の InitializeFlatSB が手続きを差し替えたウィンドウと、元の手続き。
    pub(super) flat: std::collections::BTreeMap<crate::win::user32::Hwnd, flat::Flat>,
    /// 全ての並びが分け合う、混ぜるための作業用のビットマップの大きさ (最後の並びを消すと無くなる)。
    bench: (i32, i32),
}

impl crate::win::ctx::DllState for Comctl32 {
    fn split(win: &mut crate::win::Windows) -> (&mut Self, &mut crate::win::Core) {
        (&mut win.comctl32, &mut win.core)
    }

    fn of(win: &crate::win::Windows) -> &Self {
        &win.comctl32
    }
}

/// この DLL の関数の表 ([`crate::win::api::Dll::Comctl32`] の [`crate::win::api::Dll::tables`])。win/comctl32/ の下の `static APIS` を全て並べる (sake-lint dll-layout)。
pub(in crate::win) static TABLES: [&[crate::win::api::Api]; 7] = [
    &flat::APIS,
    &imagelist::APIS,
    &imagelist::drawing::APIS,
    &imagelist::making::APIS,
    &init::APIS,
    &mouse::APIS,
    &sheet::APIS,
];

impl crate::win::ctx::SetsLastError for Comctl32 {}
