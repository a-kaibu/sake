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
mod compatible;
mod compose;
pub mod drawing;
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
mod ink;
mod layout;
pub mod layoutvtables;
mod locale;
pub mod mapchars;
mod matching;
use sake_dwrite_core::measure;
mod measuring;
mod naming;
mod needs;
mod object;
pub mod outline;
mod params;
#[cfg(kani)]
mod proofs;
use sake_dwrite_core::real;
mod sorting;
mod strings;
mod text;
mod textlayout;
mod typeset;
pub mod vtables;

use sake_gdi32::Gdi;
use sake_save::shape::{Shape, Shapes};
use sake_save::{Input, LoadError, Save, Writer};
use sake::win::leaf::Continues;
use sake::win::Reply;
use sake::win::ctx::Ctx;
use sake::end::End;
use sake::win::ole32::shared::SharedObjects;

/// dwrite.dll の状態。
#[derive(Debug, Default, Save)]
pub struct Dwrite {
    /// 全てのオブジェクト。
    #[save(1)]
    objects: SharedObjects<object::Face, object::Kind>,
    /// プロセスで一つの共有の工場 (作っていなければ `None`)。
    #[save(2)]
    shared: Option<u32>,
    /// プロセスで一つの、書体のファイルの読み手 (作っていなければ `None`)。DLL 自身も参照を一つ持つ。
    #[save(3)]
    loader: Option<u32>,
    /// 済ませた準備。
    #[save(4)]
    first: first::First,
    /// 前に受けた地域の名前。
    #[save(5)]
    names: locale::Names,
}

/// 呼んだゲストの方法の続き。
///
/// 前のビルドの保存の続きは [`mapchars::Mapping`] そのものなので、割り当ての続きは同じ欄のまま書き、描画の続きは割り当ての使わない番号の欄一つにする。
#[derive(Debug)]
pub enum Next {
    /// 文字を書体へ割り当てる頼みが、渡す側の方法を呼んだ ([`mapchars::source_answered`])。
    Mapping(Box<mapchars::Mapping>),
    /// レイアウトを描く頼みが、描き手の方法を呼んだ ([`drawing::answered`])。
    Drawing(Box<drawing::Drawing>),
    /// 行の中のオブジェクトを測る頼みが、オブジェクトの方法を呼んだ ([`measuring::answered`])。
    Measuring(Box<measuring::Measuring>),
}

/// 描画の続きの欄の番号。[`mapchars::Mapping`] はこの番号を使えない。
const DRAWING: u64 = 13;

/// 測りの続きの欄の番号。[`mapchars::Mapping`] はこの番号を使えない。
const MEASURING: u64 = 14;

impl Save for Next {
    fn save(&self, out: &mut Writer) {
        match self {
            Self::Mapping(mapping) => mapping.save(out),
            Self::Drawing(drawing) => out.field(DRAWING, drawing.as_ref()),
            Self::Measuring(measuring) => out.field(MEASURING, measuring.as_ref()),
        }
    }

    fn load(input: Input<'_>) -> Result<Self, LoadError> {
        let found = sake_save::fields(input, [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, DRAWING, MEASURING], &[])?;
        let Some((measuring, rest)) = found.split_last() else { return Err(LoadError::Malformed) };
        let Some((drawing, mapping)) = rest.split_last() else { return Err(LoadError::Malformed) };
        match (drawing, measuring) {
            (Some(drawing), None) if mapping.iter().all(Option::is_none) => drawing::Drawing::load(*drawing).map(|drawing| Self::Drawing(Box::new(drawing))),
            (None, Some(measuring)) if mapping.iter().all(Option::is_none) => measuring::Measuring::load(*measuring).map(|measuring| Self::Measuring(Box::new(measuring))),
            (None, None) => mapchars::Mapping::load(input).map(|mapping| Self::Mapping(Box::new(mapping))),
            (Some(_), _) | (_, Some(_)) => Err(LoadError::Malformed),
        }
    }

    fn shape(shapes: &Shapes) -> Shape {
        shapes.widened::<Self, mapchars::Mapping>(&[(DRAWING, drawing::Drawing::shape), (MEASURING, measuring::Measuring::shape)])
    }
}

sake::win::leaf::leaf!(Dwrite, Dwrite, continues Next, over Gdi, interfaces &vtables::INTERFACES);

impl Continues for Dwrite {
    #[flux_rs::spec(fn(&mut Ctx<Dwrite>, Next, u32, &[Vec<u8>]) -> Result<Reply, End>)]
    fn returned(ctx: &mut Ctx<'_, '_, Dwrite>, next: Next, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
        match next {
            Next::Mapping(mapping) => mapchars::source_answered(ctx, *mapping, result, contents),
            Next::Drawing(drawing) => drawing::answered(ctx, *drawing, result, contents),
            Next::Measuring(measuring) => measuring::answered(ctx, *measuring, result, contents),
        }
    }
}

/// この DLL の関数の表。win/dwrite/ の下の `static APIS` を全て並べる。
static TABLES: &[&[sake::win::api::Api]] = &[
    &api::APIS,
];

impl sake::win::ctx::SetsLastError for Dwrite {}
