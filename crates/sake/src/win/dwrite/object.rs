//! DirectWrite のオブジェクトの種類と面。参照の数は [`crate::win::ole32::shared::SharedObjects`] が数える。

use super::fonts::{FaceKey, FamilyRow, Look, Texts};
use super::format::Format;
use super::params::Params;
use super::{fontvtables, vtables};
use crate::win::ole32::com::Interface;

/// オブジェクトのポインタの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Face {
    /// 自分のインターフェイス (全ての版で一つのポインタ)。
    Main,
    /// 別のポインタの IUnknown (工場・形式・家族・文字列・ファイルの読み手)。
    Unknown,
    /// 別のポインタの IDWriteFontList (家族)。
    List,
    /// 別のポインタの IDWriteFontFaceReference (書体の実体)。
    Reference,
}

/// 家族と一覧と書体の置き場所: 持っている集まりと家族のポインタ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Home {
    /// 書体の集まり。
    pub(super) collection: u32,
    /// 書体の家族。
    pub(super) family: u32,
}

/// 書体の実体。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct FontFace {
    /// 工場。
    pub(super) factory: u32,
    /// 書体。
    pub(super) look: Look,
    /// ファイルのオブジェクト。
    pub(super) file: u32,
}

/// 工場の状態。
#[derive(Debug, Default)]
pub(super) struct Factory {
    /// 作って放していない、形式とシステムの書体の集まりの数。1 以上の間は、合わせて一つ、工場の参照を持つ
    /// (guest/dwowner.golden・dwhold.golden)。
    pub(super) users: u32,
    /// 更新を確かめる印の GetSystemFontCollection を呼んだか (guest/dwfirstchecked.golden)。
    pub(super) checked: bool,
    /// 生きている書体の実体: 鍵とポインタ。一つごとに工場の参照を一つ持つ (guest/dwhold.golden)。
    pub(super) faces: Vec<(FaceKey, u32)>,
}

/// オブジェクトの種類と状態。
#[derive(Debug)]
pub(super) enum Kind {
    /// IDWriteFactory。
    Factory(Factory),
    /// IDWriteTextFormat。
    Format(Format),
    /// IDWriteRenderingParams。
    Params(Params),
    /// IDWriteNumberSubstitution。
    Substitution,
    /// IDWriteFontCollection。
    Collection {
        /// 工場。
        factory: u32,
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
    FontFace(FontFace),
    /// IDWriteFontFile: 鍵の中身を置いたゲストの番地と、ファイルの道筋。
    File {
        /// 鍵の区画。
        key: u32,
        /// ファイルの道筋。
        path: &'static str,
    },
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
        Kind::Params(_) => (&vtables::IDWRITERENDERINGPARAMS3, &vtables::IDWRITERENDERINGPARAMS3),
        Kind::Substitution => (&vtables::IDWRITENUMBERSUBSTITUTION, &vtables::IDWRITENUMBERSUBSTITUTION),
        Kind::Collection { .. } => (&fontvtables::IDWRITEFONTCOLLECTION3, &fontvtables::IDWRITEFONTCOLLECTION3),
        Kind::Family { .. } => (&fontvtables::IDWRITEFONTFAMILY2, &fontvtables::IDWRITEFONTFAMILY_UNKNOWN),
        Kind::List { .. } => (&fontvtables::IDWRITEFONTLIST2, &fontvtables::IDWRITEFONTLIST2),
        Kind::Font { .. } => (&fontvtables::IDWRITEFONT3, &fontvtables::IDWRITEFONT3),
        Kind::FontFace(_) => (&fontvtables::IDWRITEFONTFACE7, &fontvtables::IDWRITEFONTFACE7),
        Kind::File { .. } => (&fontvtables::IDWRITEFONTFILE, &fontvtables::IDWRITEFONTFILE),
        Kind::Loader => (&fontvtables::IDWRITELOCALFONTFILELOADER, &fontvtables::IDWRITELOCALFONTFILELOADER_UNKNOWN),
        Kind::Strings(_) => (&fontvtables::IDWRITELOCALIZEDSTRINGS, &fontvtables::IDWRITELOCALIZEDSTRINGS_UNKNOWN),
    };
    match face {
        Face::Main => main,
        Face::Unknown => unknown,
        Face::List => &fontvtables::IDWRITEFONTLIST2,
        Face::Reference => &fontvtables::IDWRITEFONTFACEREFERENCE,
    }
}
