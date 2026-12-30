//! 名前つきのカーネルオブジェクトの名前空間と、そのハンドルの数。
//!
//! Windows ではイベント・セマフォ・mutex・待機可能タイマ・写像が一つの名前空間を共有する。ある種類の名前で別の種類を作ると、関数は
//! NULL を返して最後のエラーは ERROR_INVALID_HANDLE になり、別の種類の名前を開くのも同じ
//! (guest/namedmutex.golden の `kind.*`)。名前は大文字と小文字を区別する。
//!
//! 名前の表とハンドルの数はここだけが持ち、最後のハンドルが閉じると名前が消える規則もここで一度だけ書く。
//! 名前のバイトは [`ObjectName`] の中にあって外からは取り出せないので、種類ごとに名前の表を作り直すことは
//! できない。

use sake::end::End;
use sake::guest::Va;
use sake::win::ctx::Ctx;
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::namespace::read;
use sake_kernel32_core::sync::named::NameAt;

pub(crate) use sake_kernel32_core::sync::named::Name;

/// 写像の名前 (既定の ANSI コードページ) を読む。
///
/// # Errors
/// 読めない名前、長すぎる名前、UTF-16 にできない名前は `Unsupported`。
pub(crate) fn read_name(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, name: u32) -> Result<Name, End> {
    read(ctx, api, NameAt::Ansi(Va::new(name)))
}

/// 写像の名前 (UTF-16) を読む。
///
/// # Errors
/// 読めない名前、長すぎる名前、UTF-16 にできない名前は `Unsupported`。
pub(crate) fn read_name_wide(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, name: u32) -> Result<Name, End> {
    read(ctx, api, NameAt::Wide(Va::new(name)))
}
