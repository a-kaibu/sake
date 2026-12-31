//! モジュールの一覧の写し (`Module32First`・`Module32Next` と W 版)。
//!
//! 写しは作ったときの一覧で、後から変わらない。並びは EnumProcessModules と同じで先頭は実行ファイル (guest/toolmod.golden)。
//! ANSI の `Module32Next` は th32ProcessID を書かない (実機は入れ物の値のまま)。

use sake_kernel32_core::memory::regions::At as Offset;
use sake_kernel32_core::process::toolhelp::{Loaded, calls};
use sake::end::End;
use sake::guest::Va;
use sake::win::api::{Api, api, unsupported};
use sake::win::cases::Kernel32Case;
use sake::win::ctx::Ctx;
use sake::win::kernel32::walking::walking;
use sake::win::kernel32::{Kernel32, needs};
use sake::win::state;

/// モジュールの一覧の関数。
pub static APIS: [Api; 4] = [
    api!(Kernel32, "Module32First", narrow pure(walking) calls::module32_first),
    api!(Kernel32, "Module32Next", narrow pure(walking) calls::module32_next),
    api!(Kernel32, "Module32FirstW", narrow pure(walking) calls::module32_first_wide),
    api!(Kernel32, "Module32NextW", narrow pure(walking) calls::module32_next_wide),
];

/// 基底 `base` のイメージの見出しの SizeOfImage。
fn image_size(ctx: &mut Ctx<'_, '_, Kernel32>, base: u32) -> Result<u32, End> {
    let word = |ctx: &mut Ctx<'_, '_, Kernel32>, at: u32| ctx.read_or_raise::<u32>(Va::new(at))?.map_err(|_| state("モジュールの見出しを読めない"));
    let header = word(ctx, base.wrapping_add(0x3C))?;
    word(ctx, Offset { base: Offset { base, offset: header }.address(), offset: 0x50 }.address())
}

/// 今のモジュールの一覧。
///
/// # 契約
/// - 拒む: [`sake::win::Windows::module_bases`] の拒むものと、パスを測っていないモジュールがあれば `Unsupported`
/// - 後: 読み込まれているモジュールごとの基底・大きさ・パス・数 @test(sake::guests toolmod::the_default_host_matches_windows)
pub(super) fn loaded(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str) -> Result<Vec<Loaded>, End> {
    let mut modules = Vec::new();
    for base in needs::module_bases(ctx, api)? {
        let size = image_size(ctx, base)?;
        let (path, usage) = needs::module_entry(ctx, base).ok_or(unsupported(api, Kernel32Case::ModulePathUnmeasured))?;
        modules.push(Loaded { base, size, path: path.to_vec(), usage });
    }
    Ok(modules)
}
