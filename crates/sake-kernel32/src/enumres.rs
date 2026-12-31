//! 資源を列挙する関数 (kernel32 の `EnumResourceTypes`・`EnumResourceNames`・`EnumResourceLanguages` の A・W 版)。
//!
//! 全て Windows 実機 (guest/enumres.golden) で測った。順はディレクトリの順 ([`sake_pe::Resources::kinds`])。文字列の種類と
//! 名前は、ディレクトリの綴りの写しを呼び返しに渡す。名前と言語の列挙で呼び返しに渡す、調べる側の種類と名前は、A 版は
//! 引数を読み直した写し (番号はそのまま)、W 版は呼び出し元の番地そのもの。呼び返しが FALSE を返せば FALSE と
//! ERROR_RESOURCE_ENUM_USER_STOP。呼び尽くせば TRUE で、言語の列挙だけは最後のエラーを 0 にする。
//!
//! 処理は [`sake_kernel32_core::resources::enumerate`] にある。

use sake::win::encoding::Encoding;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, TRUE, api};
use sake::win::args::Hinstance;
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::images::modules;
use sake::win::series::{self, OnZero};
use sake::win::step::{Halt, concluded};
use sake_kernel32_core::resources::enumerate::{Enumeration, Listed, Passed, languages, names, types};

/// 資源を列挙する関数。
pub static APIS: [Api; 6] = [
    api!(Kernel32, "EnumResourceTypesA", enum_resource_types_a),
    api!(Kernel32, "EnumResourceTypesW", enum_resource_types_w),
    api!(Kernel32, "EnumResourceNamesA", enum_resource_names_a),
    api!(Kernel32, "EnumResourceNamesW", enum_resource_names_w),
    api!(Kernel32, "EnumResourceLanguagesA", enum_resource_languages_a),
    api!(Kernel32, "EnumResourceLanguagesW", enum_resource_languages_w),
];

/// 列挙の答え `listed` を呼び出しの返事にする。
fn replied(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, listed: Result<Listed, Halt>) -> Result<Reply, End> {
    match listed {
        Ok(Listed::Callbacks(found)) => {
            let calls = found
                .calls
                .into_iter()
                .map(|call| {
                    call.into_iter()
                        .map(|passed| match passed {
                            Passed::Value(value) => Arg::Value(value),
                            Passed::Bytes(bytes) => Arg::Block(bytes),
                        })
                        .collect()
                })
                .collect();
            Ok(series::each(found.proc, calls, OnZero::ResourceEnum { clears: found.clears }, TRUE))
        }
        Ok(Listed::Answer(answer)) => concluded(ctx, api, Ok(answer)),
        Err(halt) => concluded(ctx, api, Err(halt)),
    }
}

/// # 契約
/// - 拒む: [`types`] と同じ
/// - 後: ANSI の名前の [`types`] @test(sake::guests enumres::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Hinstance, Va, Va)) -> Result<Reply, End>)]
fn enum_resource_types_a(ctx: &mut Ctx<'_, '_, Kernel32>, (module, proc, param): (Hinstance, Va, Va)) -> Result<Reply, End> {
    let call = Enumeration { width: Encoding::Ansi, module, proc, param: param.get() };
    let listed = types(modules(ctx), call);
    replied(ctx, "EnumResourceTypesA", listed)
}

/// # 契約
/// - 拒む: [`names`] と同じ
/// - 後: ANSI の名前の [`names`] @test(sake::guests enumres::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Hinstance, Va, Va, Va)) -> Result<Reply, End>)]
fn enum_resource_names_a(ctx: &mut Ctx<'_, '_, Kernel32>, (module, kind, proc, param): (Hinstance, Va, Va, Va)) -> Result<Reply, End> {
    let call = Enumeration { width: Encoding::Ansi, module, proc, param: param.get() };
    let listed = names(modules(ctx), call, kind);
    replied(ctx, "EnumResourceNamesA", listed)
}

/// # 契約
/// - 拒む: [`languages`] と同じ
/// - 後: ANSI の名前の [`languages`] @test(sake::guests enumres::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Hinstance, Va, Va, Va, Va)) -> Result<Reply, End>)]
fn enum_resource_languages_a(ctx: &mut Ctx<'_, '_, Kernel32>, (module, kind, name, proc, param): (Hinstance, Va, Va, Va, Va)) -> Result<Reply, End> {
    let call = Enumeration { width: Encoding::Ansi, module, proc, param: param.get() };
    let listed = languages(modules(ctx), call, (kind, name));
    replied(ctx, "EnumResourceLanguagesA", listed)
}

/// # 契約
/// - 拒む: [`types`] と同じ
/// - 後: UTF-16 の名前の [`types`] @test(sake::guests enumres::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Hinstance, Va, Va)) -> Result<Reply, End>)]
fn enum_resource_types_w(ctx: &mut Ctx<'_, '_, Kernel32>, (module, proc, param): (Hinstance, Va, Va)) -> Result<Reply, End> {
    let call = Enumeration { width: Encoding::Wide, module, proc, param: param.get() };
    let listed = types(modules(ctx), call);
    replied(ctx, "EnumResourceTypesW", listed)
}

/// # 契約
/// - 拒む: [`names`] と同じ
/// - 後: UTF-16 の名前の [`names`] @test(sake::guests enumres::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Hinstance, Va, Va, Va)) -> Result<Reply, End>)]
fn enum_resource_names_w(ctx: &mut Ctx<'_, '_, Kernel32>, (module, kind, proc, param): (Hinstance, Va, Va, Va)) -> Result<Reply, End> {
    let call = Enumeration { width: Encoding::Wide, module, proc, param: param.get() };
    let listed = names(modules(ctx), call, kind);
    replied(ctx, "EnumResourceNamesW", listed)
}

/// # 契約
/// - 拒む: [`languages`] と同じ
/// - 後: UTF-16 の名前の [`languages`] @test(sake::guests enumres::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Hinstance, Va, Va, Va, Va)) -> Result<Reply, End>)]
fn enum_resource_languages_w(ctx: &mut Ctx<'_, '_, Kernel32>, (module, kind, name, proc, param): (Hinstance, Va, Va, Va, Va)) -> Result<Reply, End> {
    let call = Enumeration { width: Encoding::Wide, module, proc, param: param.get() };
    let listed = languages(modules(ctx), call, (kind, name));
    replied(ctx, "EnumResourceLanguagesW", listed)
}
