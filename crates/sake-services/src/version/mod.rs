//! version の関数の表。処理は [`sake_version_core`]。

use sake::host::HostPath;
use sake::text::Wtf8;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::kernel32::language_names::language_names;
use sake::win::kernel32::needs::exe_file_name;
use sake::win::step::Guest;
use sake_kernel32_core::files::chars::{Ansi, Wide};
use sake_kernel32_core::language::calls::{ver_language_name_a, ver_language_name_w};
use sake_winfiles::directories::Directories as _;
use sake_save::Save;
use sake_user32::desk::Desk;
use sake_version_core::calls::{Querying, query_value_a, query_value_w};
use sake_version_core::files::{Ask, Files, Info, Own, OwnInfo, Size};

use crate::shell32::Shell32;

/// version の状態。
#[derive(Debug, Default, Save)]
pub struct Version;

sake::win::leaf::leaf!(Version, Version, over Desk, beside Shell32);

/// この DLL の関数の表。
static TABLES: &[&[Api]] = &[&APIS];

/// ファイルの版の情報の関数。
static APIS: [Api; 8] = [
    api!(Version, "VerLanguageNameA", pure(language_names::<Version>) ver_language_name_a),
    api!(Version, "VerLanguageNameW", pure(language_names::<Version>) ver_language_name_w),
    api!(Version, "GetFileVersionInfoSizeA", step(files) Ask<Ansi, Size>),
    api!(Version, "GetFileVersionInfoSizeW", step(files) Ask<Wide, Size>),
    api!(Version, "GetFileVersionInfoA", step(files) Ask<Ansi, Info>),
    api!(Version, "GetFileVersionInfoW", step(files) Ask<Wide, Info>),
    api!(Version, "VerQueryValueA", pure(view) query_value_a),
    api!(Version, "VerQueryValueW", pure(view) query_value_w),
];

/// VerQueryValueA・W が借りる状態。
fn view<'a>(ctx: &'a mut Ctx<'_, '_, Version>) -> Querying<'a> {
    let process = ctx.process();
    let (_, shell, env) = ctx.neighbours();
    Querying { guest: Guest::new(env, process), lookups: &mut shell.known.lookups }
}

/// ファイルの版の情報の関数が借りる状態。
fn files<'a>(ctx: &'a mut Ctx<'_, '_, Version>) -> Files<'a> {
    let page = ctx.code_page();
    let info = OwnInfo::of(ctx.core().image_base(), ctx.core().own_resources(), page);
    let file = HostPath::new(vec![Wtf8::from(exe_file_name(&ctx.base()))]).folded();
    Files { names: ctx, own: Own { file, info } }
}

impl sake::win::ctx::SetsLastError for Version {}
