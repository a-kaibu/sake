//! sfc (システムのファイルの保護) の関数の表。処理は [`sake_winfiles::protection`]。

use sake::win::Windows;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake_save::Save;
use sake_winfiles::protection::{Protection, SystemFiles, sfc_is_file_protected};

/// sfc の状態 (プロセスごと。`sake_windows::leaves` が持つ)。sfc の関数は自分の状態を持たない。
#[derive(Debug, Default, Save)]
pub struct Sfc;

sake::win::leaf::leaf!(Sfc, Sfc);

impl sake::win::ctx::SetsLastError for Sfc {}

/// この DLL の関数の表。
static TABLES: &[&[Api]] = &[&APIS];

/// システムのファイルの保護の関数。
static APIS: [Api; 1] = [api!(Sfc, "SfcIsFileProtected", pure(protection) sfc_is_file_protected)];

/// 実機で測った、システムのディレクトリのファイルの一覧。
struct Listed;

impl SystemFiles for Listed {
    fn absent(&self, name: &str) -> bool {
        Windows::absent_dll(name).is_some()
    }
}

/// 保護の問いが借りる状態。
fn protection<'a>(ctx: &'a mut Ctx<'_, '_, Sfc>) -> Protection<'a> {
    Protection { names: ctx, system: &Listed }
}
