//! 平らなスクロールバー (comctl32 の `InitializeFlatSB`・`FlatSB_SetScrollProp`・`FlatSB_SetScrollInfo`・`FlatSB_GetScrollPos`)。
//!
//! Windows 実機 (コモンコントロール版 6、guest/flatsb.golden) で測った決まり。版 6 は平らなスクロールバーを描かず:
//! - `InitializeFlatSB` はどのウィンドウでも (NULL でも、二度目でも) 何もせず TRUE。
//! - `FlatSB_SetScrollProp` は何もせず 0 (`InitializeFlatSB` の前も後も)。
//! - `FlatSB_SetScrollInfo` は user32 の SetScrollInfo と、`FlatSB_GetScrollPos` は GetScrollPos と同じ (guest/qlieform.golden)。
//!
//! 版 6 を選ぶのは実行ファイルの manifest ([`wants_version6`])。

use crate::end::End;
use crate::guest::Va;
use crate::pe::Key;
use crate::win::api::{Api, TRUE, api, unsupported};
use crate::win::cases::Comctl32Case;
use crate::win::comctl32::Comctl32;
use crate::win::ctx::Ctx;
use crate::win::{Reply, abi::{self, Guest}};

/// 平らなスクロールバーの関数。
pub static APIS: [Api; 4] = [
    api!(Comctl32, "FlatSB_GetScrollPos", flat_get_scroll_pos),
    api!(Comctl32, "FlatSB_SetScrollInfo", flat_set_scroll_info),
    api!(Comctl32, "FlatSB_SetScrollProp", flat_set_scroll_prop),
    api!(Comctl32, "InitializeFlatSB", initialize_flat_sb),
];

#[cfg(kani)]
mod proofs;

/// 何もしない平らなスクロールバーの関数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Idle {
    /// InitializeFlatSB。
    Initialize,
    /// FlatSB_SetScrollProp。
    SetProp,
}

impl Idle {
    /// 関数の名前。
    ///
    /// # 契約
    /// - 後: 関数の名前
    const fn api(self) -> &'static str {
        match self {
            Idle::Initialize => "InitializeFlatSB",
            Idle::SetProp => "FlatSB_SetScrollProp",
        }
    }

    /// 版 6 (`version6`) での答え。
    ///
    /// # 契約
    /// - 拒む: 版 6 でなければ `None`
    /// - 後: InitializeFlatSB は TRUE、FlatSB_SetScrollProp は 0 @test(sake::guests flatsb::the_default_host_matches_windows) @kani(comctl_flat_idle)
    ///
    /// 篩型で絞らない: 版のどちらでも (選ぶだけ)
    #[flux_rs::spec(fn(Self, bool) -> Option<u32>)]
    const fn answer(self, version6: bool) -> Option<u32> {
        match self {
            Idle::Initialize if version6 => Some(TRUE),
            Idle::SetProp if version6 => Some(0),
            Idle::Initialize | Idle::SetProp => None,
        }
    }
}

/// 何もしない関数 `call` の答えを返す。
///
/// # 契約
/// - 拒む: [`is_version6`] でない実行ファイルなら `End`
/// - 後: [`Idle::answer`]。最後のエラーは変えない @test(sake::guests flatsb::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — manifest を調べた答えを覚えて止まる
fn idle(ctx: &mut Ctx<'_, '_, Comctl32>, call: Idle) -> Result<Reply, End> {
    let version6 = is_version6(ctx)?;
    call.answer(version6).map(Reply::Return).ok_or(unsupported(call.api(), Comctl32Case::FlatWithoutVersion6))
}

/// manifest の資源の種類 (RT_MANIFEST)。
const RT_MANIFEST: u16 = 24;
/// 実行ファイルの manifest の番号 (CREATEPROCESS_MANIFEST_RESOURCE_ID)。
const PROCESS_MANIFEST: u16 = 1;

/// manifest の `<assemblyIdentity>` の属性 `name` の値。
///
/// # 契約
/// - 拒む: 属性が無いか、値が引用符 (`"` か `'`) で囲まれていなければ `None`
/// - 後: 引用符の中 @test(manifests_name_the_common_controls)
fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let mut rest = tag;
    loop {
        let (before, after) = rest.split_once(name)?;
        let value = after.trim_start().strip_prefix('=').map(str::trim_start);
        if before.ends_with(|c: char| c.is_ascii_whitespace())
            && let Some(value) = value
        {
            let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''))?;
            return value.strip_prefix(quote)?.split(quote).next();
        }
        rest = after;
    }
}

/// manifest `text` がコモンコントロールの版 6 を求めるか。
///
/// # 契約
/// - 後: 名前が Microsoft.Windows.Common-Controls (大文字と小文字は問わない) で版が 6. で始まる `<assemblyIdentity>` があれば真 @test(manifests_name_the_common_controls)
fn wants_version6(text: &str) -> bool {
    text.split("<assemblyIdentity").skip(1).filter_map(|rest| rest.split('>').next()).any(|tag| {
        attribute(tag, "name").is_some_and(|name| name.eq_ignore_ascii_case("Microsoft.Windows.Common-Controls"))
            && attribute(tag, "version").is_some_and(|version| version.starts_with("6."))
    })
}

/// 実行ファイルの manifest がコモンコントロール版 6 を求めるか。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 上の答え (manifest が無いか UTF-8 で読めなければ偽)。答えはプロセスで一度だけ調べて覚える @test(sake::guests flatsb::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — manifest を読む途中で止まる
pub(in crate::win) fn is_version6(ctx: &mut Ctx<'_, '_, Comctl32>) -> Result<bool, End> {
    if let Some(known) = ctx.dll().version6 {
        return Ok(known);
    }
    let found = read_manifest(ctx)?.is_some_and(|text| wants_version6(&text));
    ctx.dll_mut().version6 = Some(found);
    Ok(found)
}

/// 実行ファイルの manifest の文字列。
///
/// # 契約
/// - 拒む: 無いか、読めないか、UTF-8 でなければ `None`。kome の失敗なら `End`
/// - 後: 最初の言語の中身 @test(sake::guests flatsb::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
fn read_manifest(ctx: &mut Ctx<'_, '_, Comctl32>) -> Result<Option<String>, End> {
    let base = ctx.core().image_base;
    let Some(data) = ctx.core().resources_of(base).ok().flatten().and_then(|resources| resources.languages(&Key::Id(RT_MANIFEST), &Key::Id(PROCESS_MANIFEST)).first().copied()) else {
        return Ok(None);
    };
    let mut bytes = vec![0u8; crate::guest::host_len(data.size)];
    if abi::read_into(ctx.process(), ctx.env(), Va::new(base.wrapping_add(data.rva)), &mut bytes).or_fault()?.is_err() {
        return Ok(None);
    }
    Ok(String::from_utf8(bytes).ok())
}

/// # 契約
/// - 拒む: [`is_version6`] でない実行ファイルなら `End`
/// - 後: 何もせず、最後のエラーを変えずに TRUE @test(sake::guests flatsb::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — manifest を調べた答えを覚えて止まる
///
/// 篩型で絞らない: ハンドルはどの値でも (見ない)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (u32,)) -> Result<Reply, End>)]
fn initialize_flat_sb(ctx: &mut Ctx<'_, '_, Comctl32>, (_hwnd,): (u32,)) -> Result<Reply, End> {
    idle(ctx, Idle::Initialize)
}

/// # 契約
/// - 拒む: [`is_version6`] でない実行ファイルなら `End`
/// - 後: 何もせず、最後のエラーを変えずに 0 @test(sake::guests flatsb::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — manifest を調べた答えを覚えて止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (見ない)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn flat_set_scroll_prop(ctx: &mut Ctx<'_, '_, Comctl32>, (_hwnd, _index, _value, _redraw): (u32, u32, u32, u32)) -> Result<Reply, End> {
    idle(ctx, Idle::SetProp)
}

/// # 契約
/// - 拒む: [`is_version6`] でない実行ファイル、[`super::needs::set_scroll_info`] の拒むものなら `End`
/// - 後: user32 の SetScrollInfo と同じ @test(sake::guests flatsb::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 範囲を替えた後で列を始める途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (user32 に渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn flat_set_scroll_info(ctx: &mut Ctx<'_, '_, Comctl32>, args: (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "FlatSB_SetScrollInfo";
    if !is_version6(ctx)? {
        return Err(unsupported(API, Comctl32Case::FlatWithoutVersion6));
    }
    super::needs::set_scroll_info(ctx, API, args)
}

/// # 契約
/// - 拒む: [`is_version6`] でない実行ファイル、[`super::needs::scroll_pos`] の拒むものなら `End`
/// - 後: user32 の GetScrollPos と同じ @test(sake::guests qlieform::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (user32 に渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (u32, u32)) -> Result<Reply, End>)]
fn flat_get_scroll_pos(ctx: &mut Ctx<'_, '_, Comctl32>, args: (u32, u32)) -> Result<Reply, End> {
    const API: &str = "FlatSB_GetScrollPos";
    if !is_version6(ctx)? {
        return Err(unsupported(API, Comctl32Case::FlatWithoutVersion6));
    }
    super::needs::scroll_pos(ctx, API, args)
}

#[cfg(test)]
mod tests {
    use super::wants_version6;

    #[test]
    fn manifests_name_the_common_controls() {
        let tag = |attributes: &str| format!("<assembly><assemblyIdentity version=\"1.0.0.0\" name=\"App\"/><dependentAssembly><assemblyIdentity {attributes}/></dependentAssembly></assembly>");
        assert!(wants_version6(&tag("type=\"win32\" name=\"Microsoft.Windows.Common-Controls\" version=\"6.0.0.0\"")));
        assert!(wants_version6(&tag("version = '6.0.0.0' name = 'microsoft.windows.common-controls'")));
        assert!(!wants_version6(&tag("name=\"Microsoft.Windows.Common-Controls\" version=\"5.82.0.0\"")));
        assert!(!wants_version6(&tag("typename=\"Microsoft.Windows.Common-Controls\" version=\"6.0.0.0\"")));
        assert!(!wants_version6(&tag("name=\"Microsoft.Windows.GdiPlus\" version=\"6.0.0.0\"")));
        // 名前と版は同じ要素のものでなければならない。
        assert!(!wants_version6("<assemblyIdentity name=\"Microsoft.Windows.Common-Controls\"/><assemblyIdentity version=\"6.0.0.0\"/>"));
        assert!(!wants_version6(""));
    }
}
