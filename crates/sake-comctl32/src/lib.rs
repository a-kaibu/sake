//! comctl32 の関数と、その状態。

use sake_user32::desk::Desk;
use sake_save::Save;

use sake::end::End;
use sake::win::Reply;
use sake::win::ctx::Ctx;
use sake::win::leaf::Continues;

#[cfg(flux)]
extern crate flux_core;

pub mod cases;
mod flat;
pub mod host;
mod imagelist;
mod init;
mod mouse;
mod needs;
mod sheet;
mod propsheet;
mod subclass;
mod toolbar;

/// comctl32 の状態 (プロセスの [`sake::win::Windows`] の一部)。
#[derive(Debug, Default, Save)]
pub struct Comctl32 {
    /// 画像の並び (ハンドルごと)。
    #[save(1)]
    lists: sake_ordered::BTreeMap<u32, imagelist::List>,
    /// 壊した画像の並びのハンドル (ImageList_GetImageCount は 0 を答える)。
    #[save(10)]
    destroyed: sake_ordered::BTreeSet<u32>,
    /// 画像の並びを流れから読んだことがあるか (初めて読んだときだけ最後のエラーが 0 になる)。
    #[save(2)]
    listed: bool,
    /// 作ったプロパティシートのページ (ハンドルごと)。
    #[save(3)]
    pages: sake_ordered::BTreeMap<u32, sheet::SheetPage>,
    /// 版 5.82 の InitializeFlatSB が手続きを差し替えたウィンドウと、元の手続き。
    #[save(4)]
    flat: sake_ordered::BTreeMap<sake::win::args::Hwnd, flat::Flat>,
    /// 全ての並びが分け合う、混ぜるための作業用のビットマップの大きさ (最後の並びを消すと無くなる)。
    #[save(5)]
    bench: (i32, i32),
    /// 手続きを重ねたウィンドウ。
    #[save(6, absent = Default::default())]
    subclassed: sake_ordered::BTreeMap<sake::win::args::Hwnd, subclass::Subclassed>,
    /// 開いているプロパティシート (ウィンドウごと)。
    #[save(7, absent = sake_ordered::BTreeMap::new())]
    sheets: sake_ordered::BTreeMap<u32, propsheet::Open>,
    /// システムのイメージ一覧 (絵の一辺の画素の数ごとのハンドル)。
    #[save(8, absent = sake_ordered::BTreeMap::new())]
    system: sake_ordered::BTreeMap<u32, u32>,
    /// ToolbarWindow32 の状態 (ウィンドウごと)。
    #[save(9, absent = sake_ordered::BTreeMap::new())]
    toolbars: sake_ordered::BTreeMap<u32, toolbar::Bar>,
}

/// 呼んだゲストの手続きの続き。
#[derive(Debug, Save)]
pub enum Next {
    /// 平らなスクロールバーの手続きが、WM_NCCALCSIZE を元の手続きへ渡した ([`flat::size_returned`])。
    #[save(1)]
    Sized(#[save(1)] flat::Sizing),
    /// ImageList_Read が IStream::Read を呼んだ ([`imagelist::read_returned`])。
    #[save(2)]
    Read(#[save(1)] Box<imagelist::Reading>),
    /// DestroyPropertySheetPage が PSPCB_RELEASE を知らせた ([`sheet::released`])。値はページ。
    #[save(3)]
    Released(#[save(1)] u32),
    /// PropertySheetA の呼んだゲストか user32 の関数が戻った ([`propsheet::resumed`])。
    #[save(4)]
    Sheet(#[save(1)] propsheet::Stage),
    /// 重ねた手続きが戻った ([`subclass::returned`])。
    #[save(5)]
    Subclass(#[save(1)] subclass::Returning),
    /// ToolbarWindow32 の手続きが呼んだ user32 の関数が戻った ([`toolbar::resumed`])。
    #[save(6)]
    Toolbar(#[save(1)] toolbar::Stage),
}

impl Continues for Comctl32 {
    #[flux_rs::spec(fn(&mut Ctx<Comctl32>, Next, u32, &[Vec<u8>]) -> Result<Reply, End>)]
    fn returned(ctx: &mut Ctx<'_, '_, Self>, next: Next, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
        match next {
            Next::Sized(sizing) => flat::size_returned(ctx, sizing, result, contents),
            Next::Read(reading) => imagelist::read_returned(ctx, *reading, result, contents),
            Next::Released(page) => sheet::released(ctx, page),
            Next::Sheet(stage) => propsheet::resumed(ctx, stage, result),
            Next::Subclass(returning) => subclass::returned(ctx, returning, result, contents),
            Next::Toolbar(stage) => toolbar::resumed(ctx, stage, result),
        }
    }
}

sake::win::leaf::leaf!(Comctl32, Comctl32, continues Next, over Desk, entries &ENTRIES);

/// ウィンドウの手続きに差し替える入口。
static ENTRIES: [sake::win::api::Api; 3] = [flat::ENTRY, subclass::ENTRY, imagelist::system::ENTRY];

/// この DLL の関数の表。src/ の下の `static APIS` を全て並べる。
pub(crate) static TABLES: &[&[sake::win::api::Api]] = &[
    &flat::APIS,
    &imagelist::APIS,
    &imagelist::drawing::APIS,
    &imagelist::icons::APIS,
    &imagelist::making::APIS,
    &init::APIS,
    &mouse::APIS,
    &propsheet::APIS,
    &sheet::APIS,
    &subclass::APIS,
    &toolbar::APIS,
];

impl sake::win::ctx::SetsLastError for Comctl32 {}
