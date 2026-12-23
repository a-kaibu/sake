//! DirectWrite: dwrite.dll の `DWriteCreateFactory` と、工場・テキストの形式・描画の設定・数字の置き換え、
//! システムの書体の集まり・家族・書体・書体の実体のオブジェクト。
//!
//! 受ける値の規則 ([`format`]・[`params`]・[`locale`]) と最後のエラーの規則 ([`first`]) はゲストのメモリに触れない関数で、
//! ゲストの読み書きは [`api`]・[`factory`]・[`text`] にある。返す値は Windows 実機の出力 (guest/dwfactory.golden・dwformat.golden・
//! dwparams.golden・dwlocale.golden・dwfirst*.golden) で確かめる。小数は x86 の stdcall の 4 バイトの語のまま運ぶ ([`real`])。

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

use crate::win::ctx::DllState;
use crate::win::ole32::shared::SharedObjects;
use crate::win::{Core, Windows};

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
}

impl DllState for Dwrite {
    fn split(win: &mut Windows) -> (&mut Self, &mut Core) {
        (&mut win.dwrite, &mut win.core)
    }

    fn of(win: &Windows) -> &Self {
        &win.dwrite
    }
}

/// この DLL の関数の表 ([`crate::win::api::Dll::Dwrite`] の [`crate::win::api::Dll::tables`])。win/dwrite/ の下の `static APIS` を全て並べる (sake-lint dll-layout)。
pub(in crate::win) static TABLES: [&[crate::win::api::Api]; 1] = [
    &api::APIS,
];

impl crate::win::ctx::SetsLastError for Dwrite {}
