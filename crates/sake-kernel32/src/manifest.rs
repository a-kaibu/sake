//! 実行ファイルの manifest (番号 1 の RT_MANIFEST) が求めるコモンコントロールの版。版 6 を求めると、読み込まれる comctl32 と
//! user32 のシステムのクラスが替わる (guest/flatsb.golden・guest/stdctl.golden)。

#[cfg(test)]
mod tests;

use sake_kernel32_core::memory::regions::At as Offset;
use sake_num::{Absent, OrAbsent as _};
use sake::end::End;
use sake::guest::{Va, host_len};
use sake::pe::Key;
use sake::win::{abi, state};
use sake::win::abi::Guest;
use sake::win::ctx::Ctx;
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::manifest::CommonControls;

/// RT_MANIFEST。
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

/// manifest `text` の求めるコモンコントロール。
///
/// # 契約
/// - 後: 名前が Microsoft.Windows.Common-Controls (大文字と小文字は問わない) の `<assemblyIdentity>` のどれかの版が 6. で始まれば版 6。名前だけがあって版 6 でなければ測っていない形 @test(manifests_name_the_common_controls)
fn wanted(text: &str) -> CommonControls {
    let tags = text.split("assemblyIdentity").skip(1).filter_map(|rest| rest.split('>').next());
    let named: Vec<_> = tags.filter(|tag| attribute(tag, "name").is_some_and(|name| name.eq_ignore_ascii_case("Microsoft.Windows.Common-Controls"))).collect();
    let version6 = named.iter().any(|tag| attribute(tag, "version").is_some_and(|version| version.starts_with("6.")));
    CommonControls { version6, measured: named.is_empty() || version6 }
}

/// 実行ファイルの manifest の文。
#[derive(Debug)]
pub struct Manifest {
    /// 文。
    pub text: String,
    /// 言語が一つだけか。
    pub single: bool,
}

/// 実行ファイルの manifest。無ければ `None`。
///
/// # 契約
/// - 拒む: manifest のあるはずの所を読めなければ `End`
/// - 後: 番号 1 の RT_MANIFEST の最初の言語の文 @test(sake::guests flatsb::the_default_host_matches_windows) @test(sake::guests dpimani::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — manifest を読むために借りる
pub fn manifest(ctx: &mut Ctx<'_, '_, Kernel32>) -> Result<Option<Manifest>, End> {
    let base = ctx.core().image_base;
    let resources = ctx.core().resources_of(base).map_err(|_| state("実行ファイルの資源"))?;
    let languages = resources.map(|resources| resources.languages(&Key::Id(RT_MANIFEST), &Key::Id(PROCESS_MANIFEST))).absent(Absent::Omitted, &[][..]);
    let (first, single) = (languages.first().copied(), languages.len() <= 1);
    let Some(data) = first else { return Ok(None) };
    let bytes = abi::read_vec(ctx.process(), ctx.env(), Va::new(Offset { base, offset: data.rva }.address()), host_len(data.size)).or_none()?.ok_or(state("manifest を読めない"))?;
    Ok(Some(Manifest { text: String::from_utf8_lossy(&bytes).into_owned(), single }))
}

/// 実行ファイルの manifest の求めるコモンコントロール。
///
/// # 契約
/// - 拒む: [`manifest`] の拒むもの
/// - 後: [`wanted`] の答え (manifest が無ければ求めない)。プロセスで一度だけ調べて覚える @test(sake::guests flatsb::the_default_host_matches_windows) @test(sake::guests stdctl::the_default_host_matches_windows) @test(sake::guests richview::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — manifest を読むために借りる
pub fn common_controls(ctx: &mut Ctx<'_, '_, Kernel32>) -> Result<CommonControls, End> {
    if let Some(known) = ctx.dll().common_controls {
        return Ok(known);
    }
    let found = match manifest(ctx)? {
        None => CommonControls { version6: false, measured: true },
        Some(Manifest { text, single }) => {
            let wanted = wanted(&text);
            CommonControls { measured: single && wanted.measured, ..wanted }
        }
    };
    ctx.dll_mut().common_controls = Some(found);
    Ok(found)
}
