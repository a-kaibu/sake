//! DirectWrite: dwrite.dll の `DWriteCreateFactory` と、工場・テキストの形式・描画の設定・数字の置き換え、
//! システムの書体の集まり・家族・書体・書体の実体のオブジェクト。
//!
//! 受ける値の規則 ([`format`]・[`params`]・[`locale`]) と最後のエラーの規則 ([`first`]) はゲストのメモリに触れない関数で、
//! ゲストの読み書きは [`api`]・[`factory`]・[`text`] にある。返す値は Windows 実機の出力 (guest/dwfactory.golden・dwformat.golden・
//! dwparams.golden・dwlocale.golden・dwfirst*.golden) で確かめる。小数は x86 の stdcall の 4 バイトの語のまま運ぶ ([`real`])。

#[cfg(flux)]
extern crate flux_core;

pub mod api;
pub mod cases;
mod collection;
mod color;
mod compose;
mod face;
mod factory;
mod fallback;
mod family;
mod file;
mod first;
mod font;
mod fonts;
pub mod fontvtables;
mod format;
pub mod grips;
mod held;
mod ids;
mod layout;
pub mod layoutvtables;
mod locale;
pub mod mapchars;
mod matching;
mod measure;
mod naming;
mod needs;
mod object;
pub mod outline;
mod params;
#[cfg(kani)]
mod proofs;
mod real;
mod sorting;
mod strings;
mod text;
mod textlayout;
mod typeset;
pub mod vtables;

use sake::win::leaf::{Continues, Nexts};
use sake::win::Reply;
use sake::win::ctx::Ctx;
use sake::end::End;
use sake::win::ole32::shared::SharedObjects;

/// dwrite.dll の状態。
#[derive(Debug, Default)]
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
    names: locale::Names,
    /// 手続きが戻るのを待つ続き。
    nexts: Nexts<Box<mapchars::Mapping>>,
}

sake::win::leaf::leaf!(Dwrite, Dwrite);

impl Continues for Dwrite {
    type Next = Box<mapchars::Mapping>;

    fn nexts(&mut self) -> &mut Nexts<Box<mapchars::Mapping>> {
        &mut self.nexts
    }

    fn returned(ctx: &mut Ctx<'_, '_, Dwrite>, next: Box<mapchars::Mapping>, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
        mapchars::source_answered(ctx, next, result, contents)
    }
}

/// この DLL の関数の表。win/dwrite/ の下の `static APIS` を全て並べる。
static TABLES: [&[sake::win::api::Api]; 1] = [
    &api::APIS,
];

impl sake::win::ctx::SetsLastError for Dwrite {}
