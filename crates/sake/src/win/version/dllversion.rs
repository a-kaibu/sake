//! 各 DLL の `DllGetVersion` (DLLVERSIONINFO と DLLVERSIONINFO2 を埋める関数) の共通の形。
//!
//! Windows 実機 (guest/shlmisc.golden の shlwapi.dll・comctl32.dll): cbSize が 20 (DLLVERSIONINFO) か 32 (DLLVERSIONINFO2) なら
//! 埋めて S_OK、他は E_INVALIDARG で何も書かない。cbSize は変えない。最後のエラーも変えない。

#[cfg(kani)]
mod proofs;

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::ctx::{Ctx, DllState};

/// DLLVERSIONINFO の大きさ。
const SIZE: u32 = 20;
/// DLLVERSIONINFO2 の大きさ。
const SIZE_2: u32 = 32;
/// S_OK。
const S_OK: u32 = 0;
/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;

/// DLL の版。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) struct DllVersion {
    /// 版の上の二つと建ての番号と QFE (版の資源の 4 語)。
    pub(in crate::win) file: [u16; 4],
    /// dwPlatformID (DLLVER_PLATFORM_WINDOWS 1・DLLVER_PLATFORM_NT 2)。
    pub(in crate::win) platform: u32,
}

/// 大きさ `size` の構造体の、cbSize の後ろに書くバイトと、書く長さ。
///
/// # 契約
/// - 拒む: 20 と 32 の他の大きさは `None`
/// - 後: 版の上、版の下、建ての番号、`platform` の 4 語。32 なら続けて dwFlags の 0 と、版の 4 語を上から詰めた ullVersion @kani(dll_version_words) @test(sake::guests shlmisc::the_default_host_matches_windows)
///
/// 篩型で絞らない: 大きさはどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32, DllVersion) -> Option<([u32; 7], usize)>)]
fn words(size: u32, version: DllVersion) -> Option<([u32; 7], usize)> {
    let [major, minor, build, qfe] = version.file;
    let high = (u32::from(major)) << 16 | u32::from(minor);
    let low = (u32::from(build)) << 16 | u32::from(qfe);
    let words = [u32::from(major), u32::from(minor), u32::from(build), version.platform, 0, low, high];
    match size {
        SIZE => Some((words, 4)),
        SIZE_2 => Some((words, 7)),
        _ => None,
    }
}

/// 版が `version` の DLL の DllGetVersion(`info`)。
///
/// # 契約
/// - 拒む: kome の失敗は `End`。読み書きできない構造体はアクセス違反の答え
/// - 後: [`words`] の語を cbSize の後ろに書いて S_OK。拒む大きさは何も書かずに E_INVALIDARG @test(sake::guests shlmisc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D>, Va, DllVersion) -> Result<Reply, End>)]
pub(in crate::win) fn answer<D: DllState>(ctx: &mut Ctx<'_, '_, D>, info: Va, version: DllVersion) -> Result<Reply, End> {
    let size = match ctx.read_or_raise::<u32>(info)? {
        Ok(size) => size,
        Err(raise) => return Ok(raise),
    };
    let Some((words, count)) = words(size, version) else { return Ok(Reply::Return(E_INVALIDARG)) };
    let bytes: Vec<u8> = words.iter().take(count).flat_map(|word| word.to_le_bytes()).collect();
    match ctx.write_or_raise(info.wrapping_add(4), &bytes)? {
        Ok(()) => Ok(Reply::Return(S_OK)),
        Err(raise) => Ok(raise),
    }
}
