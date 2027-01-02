//! DirectWrite: dwrite.dll の `DWriteCreateFactory` と、工場・テキストの形式・描画の設定・数字の置き換え、
//! システムの書体の集まり・家族・書体・書体の実体のオブジェクト。
//!
//! 受ける値の規則 ([`format`]・[`params`]・[`locale`]) と最後のエラーの規則 ([`first`]) はゲストのメモリに触れない関数で、
//! ゲストの読み書きは [`api`]・[`factory`]・[`text`] にある。返す値は Windows 実機の出力 (guest/dwfactory.golden・dwformat.golden・
//! dwparams.golden・dwlocale.golden・dwfirst*.golden) で確かめる。小数は x86 の stdcall の 4 バイトの語のまま運ぶ ([`real`])。

#[cfg(flux)]
extern crate flux_core;

pub mod api;
pub use sake_dwrite_core::cases;
mod analyzer;
mod collection;
mod face;
mod factory;
mod family;
mod file;
use sake_dwrite_core::first;
mod font;
pub mod fontvtables;
pub mod grips;
mod held;
mod interop;
mod layout;
pub mod layoutvtables;
mod mapchars;
mod measuring;
mod needs;
mod object;
pub mod outline;
mod params;
#[cfg(kani)]
mod proofs;
#[cfg(kani)]
mod rules;
#[cfg(kani)]
use sake_dwrite_core::real;
use sake_dwrite_core::format;
use sake_dwrite_core::fonts;
mod strings;
mod text;
mod textlayout;
pub mod vtables;

use sake_gdi32::Gdi;
use sake_save::Save;
use sake::win::ole32::shared::SharedObjects;

/// dwrite.dll の状態。
#[derive(Debug, Default, Save)]
pub struct Dwrite {
    /// 全てのオブジェクト。
    objects: SharedObjects<object::Face, object::Kind>,
    /// プロセスで一つの共有の工場 (作っていなければ `None`)。
    shared: Option<u32>,
    /// プロセスで一つの、書体のファイルの読み手 (作っていなければ `None`)。DLL 自身も参照を一つ持つ。
    loader: Option<u32>,
    /// 済ませた準備。
    first: first::First,
    /// 前に受けた地域の名前。
    names: sake_dwrite_core::locales::names::Names,
}

sake::win::leaf::leaf!(Dwrite, Dwrite, over Gdi, interfaces &vtables::INTERFACES);

/// この DLL の関数の表。win/dwrite/ の下の `static APIS` を全て並べる。
static TABLES: &[&[sake::win::api::Api]] = &[
    &api::APIS,
];

impl sake::win::ctx::SetsLastError for Dwrite {}
