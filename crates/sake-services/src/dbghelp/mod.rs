//! dbghelp (像とシンボルを調べる補助) の関数。

use sake_save::Save;

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_imagehlp_core::nt_header::image_nt_header;

/// dbghelp の状態。
#[derive(Debug, Default, Save)]
pub struct Dbghelp;

sake::win::leaf::leaf!(Dbghelp, Dbghelp);
impl sake::win::ctx::SetsLastError for Dbghelp {}

/// この DLL の関数の表。
static TABLES: &[&[Api]] = &[&APIS];

/// この DLL の関数。処理は sake-imagehlp-core。
static APIS: [Api; 1] = [api!(Dbghelp, "ImageNtHeader", pure(guest) image_nt_header)];

/// 呼んだプロセスのメモリ。
fn guest<'a>(ctx: &'a mut Ctx<'_, '_, Dbghelp>) -> Guest<'a> {
    let process = ctx.process();
    Guest::new(ctx.env(), process)
}
