//! 資源を列挙する関数 (kernel32 の `EnumResourceTypes`・`EnumResourceNames`・`EnumResourceLanguages` の A・W 版)。
//!
//! 全て Windows 実機 (guest/enumres.golden) で測った。順はディレクトリの順 ([`sake_pe::Resources::kinds`])。文字列の種類と
//! 名前は、ディレクトリの綴りの写しを呼び返しに渡す。名前と言語の列挙で呼び返しに渡す、調べる側の種類と名前は、A 版は
//! 引数を読み直した写し (番号はそのまま)、W 版は呼び出し元の番地そのもの。呼び返しが FALSE を返せば FALSE と
//! ERROR_RESOURCE_ENUM_USER_STOP。呼び尽くせば TRUE で、言語の列挙だけは最後のエラーを 0 にする。

use crate::end::End;
use crate::guest::Va;
use crate::pe::Key;
use crate::win::Reply;
use crate::win::api::{Api, TRUE, api, unsupported};
use crate::win::args::Hinstance;
use crate::win::callback::Arg;
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::folders::Chars;
use crate::win::kernel32::path::encode_units;
use crate::win::kernel32::findres::read_key;
use crate::win::series::{self, OnZero};

/// 資源を列挙する関数。
pub static APIS: [Api; 6] = [
    api!(Kernel32, "EnumResourceTypesA", enum_resource_types_a),
    api!(Kernel32, "EnumResourceTypesW", enum_resource_types_w),
    api!(Kernel32, "EnumResourceNamesA", enum_resource_names_a),
    api!(Kernel32, "EnumResourceNamesW", enum_resource_names_w),
    api!(Kernel32, "EnumResourceLanguagesA", enum_resource_languages_a),
    api!(Kernel32, "EnumResourceLanguagesW", enum_resource_languages_w),
];

/// 呼び返しに渡す、ディレクトリの鍵の引数 (番号はその値、文字列は 0 で終わる写し)。
///
/// # 契約
/// - 拒む: ANSI のコードページに無い名前 (A 版) なら `Unsupported`
/// - 後: 番号の値か、呼び返しの間だけ有る写しの番地 @test(sake::guests enumres::the_default_host_matches_windows)
///
/// 篩型で絞らない: 鍵はどの値でも (写すだけ)
fn argument(ctx: &Ctx<'_, '_, Kernel32>, api: &'static str, chars: Chars, key: &Key) -> Result<Arg, End> {
    Ok(match key {
        Key::Id(id) => Arg::Value(u32::from(*id)),
        Key::Name(units) => {
            let bytes = match chars {
                Chars::Ansi => {
                    let code_page = ctx.core().code_page;
                    let mut bytes = encode_units(units, code_page).map_err(|_| unsupported(api, Kernel32Case::NonAsciiResourceName))?;
                    bytes.push(0);
                    bytes
                }
                Chars::Wide => units.iter().chain(&[0]).flat_map(|unit| unit.to_le_bytes()).collect(),
            };
            Arg::Block(bytes)
        }
    })
}

/// 調べる側の種類か名前の引数 `given` の、鍵と呼び返しに渡す引数。
///
/// # 契約
/// - 拒む: [`read_key`] の拒む名前
/// - 後: A 版は鍵の写し ([`argument`])、W 版は `given` そのもの。読めなければ ERROR_INVALID_PARAMETER で FALSE @test(sake::guests enumres::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (読むだけ)
fn asked(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, chars: Chars, given: Va) -> Result<Result<(Key, Arg), Reply>, End> {
    let key = match read_key(ctx, api, chars, given)? {
        Ok(key) => key,
        Err(reply) => return Ok(Err(reply)),
    };
    let passed = match chars {
        Chars::Ansi => argument(ctx, api, chars, &key)?,
        Chars::Wide => Arg::Value(given.get()),
    };
    Ok(Ok((key, passed)))
}

/// 列挙の関数の引数。
struct Call {
    /// 呼んだ関数の名前。
    api: &'static str,
    /// A 版か W 版か。
    chars: Chars,
    /// 渡されたモジュール (呼び返しにはこのまま渡す)。
    module: u32,
    /// 呼び返しの手続き。
    proc: Va,
    /// 呼び返しに渡す利用者の値。
    param: u32,
}

impl Call {
    /// 資源の表を引くモジュール (NULL は実行ファイル) の資源。
    ///
    /// # 契約
    /// - 拒む: 知らないモジュールなら `Unsupported`
    /// - 後: そのモジュールの資源の表の写し (資源のディレクトリが無ければ `None`) @test(sake::guests enumres::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    fn resources(&self, ctx: &Ctx<'_, '_, Kernel32>) -> Result<Option<crate::pe::Resources>, End> {
        let module = if self.module == 0 { ctx.core().image_base } else { self.module };
        match ctx.core().resources_of(module) {
            Ok(resources) => Ok(resources.cloned()),
            Err(_) => Err(unsupported(self.api, Kernel32Case::NotImageHandle)),
        }
    }

    /// 呼び返しの列 (`middle` はモジュールと利用者の値の間の引数)。
    fn each(&self, middle: Vec<Vec<Arg>>, clears: bool) -> Reply {
        let calls = middle
            .into_iter()
            .map(|middle| {
                let mut args = vec![Arg::Value(self.module)];
                args.extend(middle);
                args.push(Arg::Value(self.param));
                args
            })
            .collect();
        series::each(self.proc, calls, OnZero::ResourceEnum { clears }, TRUE)
    }
}

/// 種類の列挙。
///
/// # 契約
/// - 拒む: [`Call::resources`] と [`argument`] の拒むもの
/// - 後: 種類ごとに呼び返す列 @test(sake::guests enumres::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
fn types(ctx: &mut Ctx<'_, '_, Kernel32>, call: &Call) -> Result<Reply, End> {
    let Some(resources) = call.resources(ctx)? else { return ctx.fail(WinError::RESOURCE_DATA_NOT_FOUND, 0) };
    let mut calls = Vec::new();
    for kind in resources.kinds() {
        calls.push(vec![argument(ctx, call.api, call.chars, kind)?]);
    }
    Ok(call.each(calls, false))
}

/// 調べる側の引数 `given` を読んだ、呼んだモジュールの資源と鍵と呼び返しに渡す引数。
///
/// # 契約
/// - 拒む: [`Call::resources`]・[`asked`] の拒むもの
/// - 後: 資源と、`given` の順の鍵と引数。読めなければ [`asked`] の答え、資源のディレクトリが無ければ ERROR_RESOURCE_DATA_NOT_FOUND で FALSE @test(sake::guests enumres::the_default_host_matches_windows) @test(sake::guests rawptrk::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (読むだけ)
fn searched(ctx: &mut Ctx<'_, '_, Kernel32>, call: &Call, given: &[Va]) -> Result<Result<(crate::pe::Resources, Vec<(Key, Arg)>), Reply>, End> {
    let resources = call.resources(ctx)?;
    let mut read = Vec::new();
    for &given in given {
        match asked(ctx, call.api, call.chars, given)? {
            Ok(one) => read.push(one),
            Err(reply) => return Ok(Err(reply)),
        }
    }
    let Some(resources) = resources else { return ctx.fail(WinError::RESOURCE_DATA_NOT_FOUND, 0).map(Err) };
    Ok(Ok((resources, read)))
}

/// 名前の列挙。
///
/// # 契約
/// - 拒む: [`searched`]・[`argument`] の拒むもの
/// - 後: 名前ごとに呼び返す列。種類が無ければ ERROR_RESOURCE_TYPE_NOT_FOUND で FALSE @test(sake::guests enumres::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
fn names(ctx: &mut Ctx<'_, '_, Kernel32>, call: &Call, kind: Va) -> Result<Reply, End> {
    let (resources, read) = match searched(ctx, call, &[kind])? {
        Ok(found) => found,
        Err(reply) => return Ok(reply),
    };
    let [(kind, passed)] = <[_; 1]>::try_from(read).map_err(|_| crate::win::state("読んだ鍵の数"))?;
    let mut calls = Vec::new();
    for name in resources.names(&kind) {
        calls.push(vec![passed.clone(), argument(ctx, call.api, call.chars, name)?]);
    }
    if calls.is_empty() {
        return ctx.fail(WinError::RESOURCE_TYPE_NOT_FOUND, 0);
    }
    Ok(call.each(calls, false))
}

/// 言語の列挙。
///
/// # 契約
/// - 拒む: [`searched`] の拒むもの
/// - 後: 言語ごとに呼び返す列。種類が無ければ ERROR_RESOURCE_TYPE_NOT_FOUND、名前が無ければ ERROR_RESOURCE_NAME_NOT_FOUND で FALSE @test(sake::guests enumres::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
fn languages(ctx: &mut Ctx<'_, '_, Kernel32>, call: &Call, (kind, name): (Va, Va)) -> Result<Reply, End> {
    let (resources, read) = match searched(ctx, call, &[kind, name])? {
        Ok(found) => found,
        Err(reply) => return Ok(reply),
    };
    let [(kind, passed_kind), (name, passed_name)] = <[_; 2]>::try_from(read).map_err(|_| crate::win::state("読んだ鍵の数"))?;
    if !resources.has_kind(&kind) {
        return ctx.fail(WinError::RESOURCE_TYPE_NOT_FOUND, 0);
    }
    let calls: Vec<Vec<Arg>> = resources.languages(&kind, &name).iter().map(|data| vec![passed_kind.clone(), passed_name.clone(), Arg::Value(u32::from(data.language))]).collect();
    if calls.is_empty() {
        return ctx.fail(WinError::RESOURCE_NAME_NOT_FOUND, 0);
    }
    Ok(call.each(calls, true))
}

/// # 契約
/// - 拒む: [`types`] と同じ
/// - 後: ANSI の名前の [`types`] @test(sake::guests enumres::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Hinstance, Va, Va)) -> Result<Reply, End>)]
fn enum_resource_types_a(ctx: &mut Ctx<'_, '_, Kernel32>, (module, proc, param): (Hinstance, Va, Va)) -> Result<Reply, End> {
    types(ctx, &Call { api: "EnumResourceTypesA", chars: Chars::Ansi, module: module.0, proc, param: param.get() })
}

/// # 契約
/// - 拒む: [`types`] と同じ
/// - 後: UTF-16 の名前の [`types`] @test(sake::guests enumres::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Hinstance, Va, Va)) -> Result<Reply, End>)]
fn enum_resource_types_w(ctx: &mut Ctx<'_, '_, Kernel32>, (module, proc, param): (Hinstance, Va, Va)) -> Result<Reply, End> {
    types(ctx, &Call { api: "EnumResourceTypesW", chars: Chars::Wide, module: module.0, proc, param: param.get() })
}

/// # 契約
/// - 拒む: [`names`] と同じ
/// - 後: ANSI の名前の [`names`] @test(sake::guests enumres::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Hinstance, Va, Va, Va)) -> Result<Reply, End>)]
fn enum_resource_names_a(ctx: &mut Ctx<'_, '_, Kernel32>, (module, kind, proc, param): (Hinstance, Va, Va, Va)) -> Result<Reply, End> {
    names(ctx, &Call { api: "EnumResourceNamesA", chars: Chars::Ansi, module: module.0, proc, param: param.get() }, kind)
}

/// # 契約
/// - 拒む: [`names`] と同じ
/// - 後: UTF-16 の名前の [`names`] @test(sake::guests enumres::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Hinstance, Va, Va, Va)) -> Result<Reply, End>)]
fn enum_resource_names_w(ctx: &mut Ctx<'_, '_, Kernel32>, (module, kind, proc, param): (Hinstance, Va, Va, Va)) -> Result<Reply, End> {
    names(ctx, &Call { api: "EnumResourceNamesW", chars: Chars::Wide, module: module.0, proc, param: param.get() }, kind)
}

/// # 契約
/// - 拒む: [`languages`] と同じ
/// - 後: ANSI の名前の [`languages`] @test(sake::guests enumres::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Hinstance, Va, Va, Va, Va)) -> Result<Reply, End>)]
fn enum_resource_languages_a(ctx: &mut Ctx<'_, '_, Kernel32>, (module, kind, name, proc, param): (Hinstance, Va, Va, Va, Va)) -> Result<Reply, End> {
    languages(ctx, &Call { api: "EnumResourceLanguagesA", chars: Chars::Ansi, module: module.0, proc, param: param.get() }, (kind, name))
}

/// # 契約
/// - 拒む: [`languages`] と同じ
/// - 後: UTF-16 の名前の [`languages`] @test(sake::guests enumres::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Hinstance, Va, Va, Va, Va)) -> Result<Reply, End>)]
fn enum_resource_languages_w(ctx: &mut Ctx<'_, '_, Kernel32>, (module, kind, name, proc, param): (Hinstance, Va, Va, Va, Va)) -> Result<Reply, End> {
    languages(ctx, &Call { api: "EnumResourceLanguagesW", chars: Chars::Wide, module: module.0, proc, param: param.get() }, (kind, name))
}
