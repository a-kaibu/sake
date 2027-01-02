//! DirectWrite のオブジェクトの種類と面。参照の数は [`sake::win::ole32::shared::SharedObjects`] が数える。

use sake_dwrite_core::analysis::numbers::rules::Digits;
use sake_save::Save;
pub(super) use sake_dwrite_core::unknown::ids::Face;
use sake_dwrite_core::factory::system::Gathered;
pub(super) use sake_dwrite_core::collections::Model;
pub(super) use sake_dwrite_core::giving::Home;
use super::fonts::{FaceKey, FamilyRow, FontRow, Look, Texts};
use super::format::Format;
use super::layout::state::Layout;
use super::params::Params;
use super::analyzer;
use super::{fontvtables, interop, layoutvtables, vtables};
use sake::win::ole32::com::Interface;

/// 書体の実体。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) struct FontFace {
    /// 工場。
    pub(super) factory: u32,
    /// 書体。
    pub(super) look: Look,
    /// ファイルのオブジェクト。
    pub(super) file: u32,
    /// 実体の種類 (DWRITE_FONT_FACE_TYPE)。
    pub(super) declared: u32,
}

/// ゲストへ渡した書体の表。同じ表は同じ区画を渡し、実体が在る間は放しても残る (guest/dwedge.golden の table)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) struct Lent {
    /// 表の名前。
    pub(super) tag: u32,
    /// 中身を置いた区画。
    pub(super) base: u32,
    /// 大きさ。
    pub(super) size: u32,
}

/// 工場の状態。
#[derive(Debug, Default, Save)]
pub(super) struct Factory {
    /// 配ったシステムの書体の集まり。
    pub(super) system: Gathered,
    /// 生きている書体の実体: 鍵とポインタ。一つごとに工場の参照を一つ持つ (guest/dwhold.golden)。
    pub(super) faces: Vec<(FaceKey, u32)>,
    /// ファイルから作った生きている実体: 鍵と種類とポインタ。書体から引いた実体とは分け合わない (guest/dwfiles.golden)。
    pub(super) made: Vec<((FaceKey, u32), u32)>,
    /// 参照のある間の GDI との行き来。一つだけで、工場の参照を一つ持つ (guest/dwgdi.golden)。
    pub(super) interop: Option<u32>,
}

/// オブジェクトの種類と状態。
#[derive(Debug, Save)]
pub(super) enum Kind {
    /// IDWriteFactory。
    Factory(Factory),
    /// IDWriteTextFormat。
    Format(Format),
    /// IDWriteTextLayout。
    Layout(Box<Layout>),
    /// IDWriteRenderingParams。
    Params(Params),
    /// IDWriteNumberSubstitution。
    Substitution(Digits),
    /// IDWriteTextAnalyzer から IDWriteTextAnalyzer2。
    Analyzer,
    /// IDWriteGdiInterop と IDWriteGdiInterop1。
    Interop {
        /// 作った工場。
        factory: u32,
    },
    /// IDWriteFontFallback。
    Fallback {
        /// 工場。
        factory: u32,
    },
    /// IDWriteFontCollection。
    Collection {
        /// 工場。
        factory: u32,
        /// 家族の分け方。
        model: Model,
        /// 更新を確かめた後の並びか。
        renewed: bool,
    },
    /// IDWriteFontFamily。
    Family {
        /// 書体の集まり。
        collection: u32,
        /// 表の家族。
        row: &'static FamilyRow,
    },
    /// IDWriteFontList。
    List {
        /// 集まりと家族。
        home: Home,
        /// 書体の並び。
        fonts: Vec<Look>,
    },
    /// IDWriteFont。
    Font {
        /// 集まりと家族。
        home: Home,
        /// 書体。
        look: Look,
    },
    /// IDWriteFontFace。
    FontFace {
        /// 書体の実体。
        face: FontFace,
        /// 渡した表。
        tables: Vec<Lent>,
    },
    /// IDWriteFontFile: 鍵の中身を置いたゲストの番地と、中の書体の一つ。
    File {
        /// 鍵の区画。
        key: u32,
        /// 中の書体の一つ。
        row: &'static FontRow,
    },
    /// CreateEllipsisTrimmingSign の印: 「…」のレイアウト。
    Sign(Box<Layout>),
    /// IDWriteLocalFontFileLoader。
    Loader,
    /// IDWriteLocalizedStrings。
    Strings(Texts),
}

/// `kind` のオブジェクトの `face` の仮想関数の表。
///
/// # 契約
/// - 後: 種類と面ごとの表。その面を別のポインタで持たない種類は、自分のインターフェイスの表 @test(sake::guests dwfactory::the_default_host_matches_windows) @test(sake::guests dwformat::the_default_host_matches_windows) @test(sake::guests dwparams::the_default_host_matches_windows) @test(sake::guests dwobj::the_default_host_matches_windows)
pub(super) const fn interface(kind: &Kind, face: Face) -> &'static Interface {
    let (main, unknown) = match kind {
        Kind::Factory(_) => (&vtables::IDWRITEFACTORY7, &vtables::IDWRITEFACTORY_UNKNOWN),
        Kind::Format(_) => (&vtables::IDWRITETEXTFORMAT3, &vtables::IDWRITETEXTFORMAT_UNKNOWN),
        Kind::Layout(_) => (&layoutvtables::IDWRITETEXTLAYOUT4, &layoutvtables::IDWRITETEXTLAYOUT_UNKNOWN),
        Kind::Sign(_) => (&vtables::IDWRITEINLINEOBJECT, &vtables::IDWRITEINLINEOBJECT),
        Kind::Params(_) => (&vtables::IDWRITERENDERINGPARAMS3, &vtables::IDWRITERENDERINGPARAMS3),
        Kind::Substitution(_) => (&vtables::IDWRITENUMBERSUBSTITUTION, &vtables::IDWRITENUMBERSUBSTITUTION),
        Kind::Interop { .. } => (&interop::IDWRITEGDIINTEROP1, &interop::IDWRITEGDIINTEROP1),
        Kind::Fallback { .. } => (&fontvtables::IDWRITEFONTFALLBACK1, &fontvtables::IDWRITEFONTFALLBACK_UNKNOWN),
        Kind::Collection { .. } => (&fontvtables::IDWRITEFONTCOLLECTION3, &fontvtables::IDWRITEFONTCOLLECTION3),
        Kind::Family { .. } => (&fontvtables::IDWRITEFONTFAMILY2, &fontvtables::IDWRITEFONTFAMILY_UNKNOWN),
        Kind::List { .. } => (&fontvtables::IDWRITEFONTLIST2, &fontvtables::IDWRITEFONTLIST2),
        Kind::Font { .. } => (&fontvtables::IDWRITEFONT3, &fontvtables::IDWRITEFONT3),
        Kind::FontFace { .. } => (&fontvtables::IDWRITEFONTFACE7, &fontvtables::IDWRITEFONTFACE7),
        Kind::File { .. } => (&fontvtables::IDWRITEFONTFILE, &fontvtables::IDWRITEFONTFILE),
        Kind::Analyzer => (&analyzer::IDWRITETEXTANALYZER2, &analyzer::IDWRITETEXTANALYZER_UNKNOWN),
        Kind::Loader => (&fontvtables::IDWRITELOCALFONTFILELOADER, &fontvtables::IDWRITELOCALFONTFILELOADER_UNKNOWN),
        Kind::Strings(_) => (&fontvtables::IDWRITELOCALIZEDSTRINGS, &fontvtables::IDWRITELOCALIZEDSTRINGS_UNKNOWN),
    };
    match face {
        Face::Main => main,
        Face::Unknown => unknown,
        Face::Format => &vtables::IDWRITETEXTFORMAT3,
        Face::List => &fontvtables::IDWRITEFONTLIST2,
        Face::Reference => &fontvtables::IDWRITEFONTFACEREFERENCE,
    }
}
