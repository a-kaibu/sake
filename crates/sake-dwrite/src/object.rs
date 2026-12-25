//! DirectWrite のオブジェクトの種類と面。参照の数は [`sake::win::ole32::shared::SharedObjects`] が数える。

use sake_save::Save;
use super::fonts::{FaceKey, FamilyRow, FontRow, Look, Texts};
use super::format::Format;
use super::layout::state::Layout;
use super::params::Params;
use super::{fontvtables, layoutvtables, vtables};
use sake::win::ole32::com::Interface;

/// オブジェクトのポインタの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
pub(super) enum Face {
    /// 自分のインターフェイス (全ての版で一つのポインタ)。
    #[save(1)]
    Main,
    /// 別のポインタの IDWriteTextFormat (レイアウト)。
    #[save(2)]
    Format,
    /// 別のポインタの IUnknown (工場・形式・家族・文字列・ファイルの読み手)。
    #[save(3)]
    Unknown,
    /// 別のポインタの IDWriteFontList (家族)。
    #[save(4)]
    List,
    /// 別のポインタの IDWriteFontFaceReference (書体の実体)。
    #[save(5)]
    Reference,
}

/// 家族と一覧と書体の置き場所: 持っている集まりと家族のポインタ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) struct Home {
    /// 書体の集まり。
    #[save(1)]
    pub(super) collection: u32,
    /// 書体の家族。
    #[save(2)]
    pub(super) family: u32,
}

/// 書体の実体。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) struct FontFace {
    /// 工場。
    #[save(1)]
    pub(super) factory: u32,
    /// 書体。
    #[save(2)]
    pub(super) look: Look,
    /// ファイルのオブジェクト。
    #[save(3)]
    pub(super) file: u32,
}

/// ゲストへ渡した書体の表。同じ表は同じ区画を渡し、実体が在る間は放しても残る (guest/dwedge.golden の table)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) struct Lent {
    /// 表の名前。
    #[save(1)]
    pub(super) tag: u32,
    /// 中身を置いた区画。
    #[save(2)]
    pub(super) base: u32,
    /// 大きさ。
    #[save(3)]
    pub(super) size: u32,
}

/// 家族の分け方 (DWRITE_FONT_FAMILY_MODEL)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Model {
    /// 活字の家族 (TYPOGRAPHIC)。
    #[save(1)]
    Typographic,
    /// 太さ・幅・傾き (WEIGHT_STRETCH_STYLE)。
    #[save(2)]
    Shapes,
}

/// システムの書体の集まりの求め方: 同じ工場で同じ求め方の集まりは、生きている間は一つを分け合う (guest/dwcollect.golden)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) struct Asked {
    /// 取り寄せられる書体も含めるか。含めても、機械に取り寄せる書体は無いので中身は変わらない。
    #[save(1)]
    pub(super) remote: bool,
    /// 家族の分け方。
    #[save(2)]
    pub(super) model: Model,
}

impl Asked {
    /// 求め方を選ばない集まり: GetSystemFontCollection と、集まりを渡さない CreateTextFormat。
    pub(super) const USUAL: Asked = Asked { remote: false, model: Model::Shapes };
}

/// 工場の状態。
#[derive(Debug, Default, Save)]
pub(super) struct Factory {
    /// 更新を確かめる印の GetSystemFontCollection を呼んだか (guest/dwfirstchecked.golden)。呼んだ後の集まりは並びが新しい
    /// (guest/dwfresh.golden)。
    #[save(1)]
    pub(super) checked: bool,
    /// 分け合う、生きているシステムの書体の集まり: 求め方とポインタ。一つごとに工場の参照を一つ持つ (guest/dwcollect.golden)。
    #[save(2)]
    pub(super) collections: Vec<(Asked, u32)>,
    /// 生きている書体の実体: 鍵とポインタ。一つごとに工場の参照を一つ持つ (guest/dwhold.golden)。
    #[save(3)]
    pub(super) faces: Vec<(FaceKey, u32)>,
}

/// オブジェクトの種類と状態。
#[derive(Debug, Save)]
pub(super) enum Kind {
    /// IDWriteFactory。
    #[save(1)]
    Factory(#[save(1)] Factory),
    /// IDWriteTextFormat。
    #[save(2)]
    Format(#[save(1)] Format),
    /// IDWriteTextLayout。
    #[save(3)]
    Layout(#[save(1)] Box<Layout>),
    /// IDWriteRenderingParams。
    #[save(4)]
    Params(#[save(1)] Params),
    /// IDWriteNumberSubstitution。
    #[save(5)]
    Substitution,
    /// IDWriteFontFallback。
    #[save(6)]
    Fallback {
        /// 工場。
        #[save(1)]
        factory: u32,
    },
    /// IDWriteFontCollection。
    #[save(7)]
    Collection {
        /// 工場。
        #[save(1)]
        factory: u32,
        /// 家族の分け方。
        #[save(2)]
        model: Model,
        /// 更新を確かめた後の並びか。
        #[save(3)]
        renewed: bool,
    },
    /// IDWriteFontFamily。
    #[save(8)]
    Family {
        /// 書体の集まり。
        #[save(1)]
        collection: u32,
        /// 表の家族。
        #[save(2)]
        row: &'static FamilyRow,
    },
    /// IDWriteFontList。
    #[save(9)]
    List {
        /// 集まりと家族。
        #[save(1)]
        home: Home,
        /// 書体の並び。
        #[save(2)]
        fonts: Vec<Look>,
    },
    /// IDWriteFont。
    #[save(10)]
    Font {
        /// 集まりと家族。
        #[save(1)]
        home: Home,
        /// 書体。
        #[save(2)]
        look: Look,
    },
    /// IDWriteFontFace。
    #[save(11)]
    FontFace {
        /// 書体の実体。
        #[save(1)]
        face: FontFace,
        /// 渡した表。
        #[save(2)]
        tables: Vec<Lent>,
    },
    /// IDWriteFontFile: 鍵の中身を置いたゲストの番地と、中の書体の一つ。
    #[save(12)]
    File {
        /// 鍵の区画。
        #[save(1)]
        key: u32,
        /// 中の書体の一つ。
        #[save(2)]
        row: &'static FontRow,
    },
    /// IDWriteLocalFontFileLoader。
    #[save(13)]
    Loader,
    /// IDWriteLocalizedStrings。
    #[save(14)]
    Strings(#[save(1)] Texts),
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
        Kind::Params(_) => (&vtables::IDWRITERENDERINGPARAMS3, &vtables::IDWRITERENDERINGPARAMS3),
        Kind::Substitution => (&vtables::IDWRITENUMBERSUBSTITUTION, &vtables::IDWRITENUMBERSUBSTITUTION),
        Kind::Fallback { .. } => (&fontvtables::IDWRITEFONTFALLBACK1, &fontvtables::IDWRITEFONTFALLBACK_UNKNOWN),
        Kind::Collection { .. } => (&fontvtables::IDWRITEFONTCOLLECTION3, &fontvtables::IDWRITEFONTCOLLECTION3),
        Kind::Family { .. } => (&fontvtables::IDWRITEFONTFAMILY2, &fontvtables::IDWRITEFONTFAMILY_UNKNOWN),
        Kind::List { .. } => (&fontvtables::IDWRITEFONTLIST2, &fontvtables::IDWRITEFONTLIST2),
        Kind::Font { .. } => (&fontvtables::IDWRITEFONT3, &fontvtables::IDWRITEFONT3),
        Kind::FontFace { .. } => (&fontvtables::IDWRITEFONTFACE7, &fontvtables::IDWRITEFONTFACE7),
        Kind::File { .. } => (&fontvtables::IDWRITEFONTFILE, &fontvtables::IDWRITEFONTFILE),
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
