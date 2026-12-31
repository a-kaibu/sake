//! imagehlp (実行ファイルの像) の関数。

use sake_save::Save;
use core::fmt::Debug;

use sake::end::End;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};
use sake_imagehlp_core::calls;
use sake_imagehlp_core::cert::calls::{Add, Asking, Data, Enumerate, Header, Remove};
use sake_imagehlp_core::digest::calls::{DigestStream, Got, Imaging, Want};
use sake_winapi::invoke::Invoke;
use sake_winfiles::rework::{Rework, Reworking};
use sake_winfiles::searching::Searching;
use sake_imagehlp_core::tree::calls::{make_sure_directory_path_exists, search_tree_for_file};
use sake_imagehlp_core::undname::api::{undecorate_symbol_name, undecorate_symbol_name_w};

/// imagehlp の状態。
#[derive(Debug, Default, Save)]
pub struct Imagehlp;

sake::win::leaf::leaf!(Imagehlp, Imagehlp);

/// この DLL の関数の表。
static TABLES: &[&[Api]] = &[&APIS];

/// この DLL の関数。処理は sake-imagehlp-core。
static APIS: [Api; 11] = [
    api!(Imagehlp, "CheckSumMappedFile", pure(guest) calls::check_sum_mapped_file),
    api!(Imagehlp, "ImageAddCertificate", step(files) Asking<Add>),
    api!(Imagehlp, "ImageEnumerateCertificates", step(files) Asking<Enumerate>),
    api!(Imagehlp, "ImageGetCertificateData", step(files) Asking<Data>),
    api!(Imagehlp, "ImageGetCertificateHeader", step(files) Asking<Header>),
    api!(Imagehlp, "ImageGetDigestStream", step(images) DigestStream),
    api!(Imagehlp, "ImageRemoveCertificate", step(files) Asking<Remove>),
    api!(Imagehlp, "MakeSureDirectoryPathExists", pure(directories) make_sure_directory_path_exists),
    api!(Imagehlp, "SearchTreeForFile", pure(directories) search_tree_for_file),
    api!(Imagehlp, "UnDecorateSymbolName", pure(guest) undecorate_symbol_name),
    api!(Imagehlp, "UnDecorateSymbolNameW", pure(guest) undecorate_symbol_name_w),
];

/// 呼んだプロセスのメモリ。
fn guest<'a>(ctx: &'a mut Ctx<'_, '_, Imagehlp>) -> Guest<'a> {
    let process = ctx.process();
    Guest::new(ctx.env(), process)
}

/// 開いたファイル。
fn files<'a>(ctx: &'a mut Ctx<'_, '_, Imagehlp>) -> &'a mut dyn Reworking {
    ctx
}

/// 開いたファイルとヒープ。
fn images<'a>(ctx: &'a mut Ctx<'_, '_, Imagehlp>) -> &'a mut dyn Imaging {
    ctx
}

/// ファイルの名前と記憶域。
fn directories<'a>(ctx: &'a mut Ctx<'_, '_, Imagehlp>) -> &'a mut dyn Searching {
    ctx
}

impl Carry<Imagehlp> for Want {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Imagehlp>, keep: Keep<N>) -> Result<Carried<Got, N>, End> {
        Ok(match self {
            Want::Read(rework) => match rework.carry(ctx, keep)? {
                Carried::Now(read, keep) => Carried::Now(Got::Read(read), keep),
                Carried::Later(reply) => Carried::Later(reply),
            },
            Want::Feed(invoke) => match invoke.carry(ctx, keep)? {
                Carried::Now(returned, keep) => Carried::Now(Got::Fed(returned.value), keep),
                Carried::Later(reply) => Carried::Later(reply),
            },
        })
    }

    fn received(arrived: Arrived<'_>) -> Result<Got, End> {
        if let Arrived::Whole(_) = arrived {
            return <Rework as Carry<Imagehlp>>::received(arrived).map(Got::Read);
        }
        <Invoke as Carry<Imagehlp>>::received(arrived).map(|returned| Got::Fed(returned.value))
    }
}

impl sake::win::ctx::SetsLastError for Imagehlp {}
