//! DirectWrite のインターフェイスの IID と、オブジェクトが照会に答える面。IID は dwrite.h から dwrite_3.h の値。

#[cfg(kani)]
mod proofs;

use sake_num::guid;
use sake_save::Save;

/// IUnknown の IID。
pub const IID_IUNKNOWN: [u8; 16] = guid(0x00000000_0000_0000_C000_000000000046);
/// E_NOINTERFACE。
pub const E_NOINTERFACE: u32 = 0x8000_4002;
/// E_NOTIMPL。
const E_NOTIMPL: u32 = 0x8000_4001;

/// オブジェクトのポインタの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
pub enum Face {
    /// 自分のインターフェイス (全ての版で一つのポインタ)。
    Main,
    /// 別のポインタの IDWriteTextFormat (レイアウト)。
    Format,
    /// 別のポインタの IUnknown (工場・形式・家族・文字列・ファイルの読み手)。
    Unknown,
    /// 別のポインタの IDWriteFontList (家族)。
    List,
    /// 別のポインタの IDWriteFontFaceReference (書体の実体)。
    Reference,
}

/// オブジェクトの種類 (照会に答える面が決まるもの)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    /// 工場。
    Factory,
    /// テキストの形式。
    Format,
    /// テキストのレイアウト。
    Layout,
    /// 切り詰めの印 (IDWriteInlineObject)。
    Sign,
    /// 描画の設定。
    Params,
    /// 数字の置き換え。
    Substitution,
    /// GDI との行き来。
    Interop,
    /// 代わりの書体の決まり。
    Fallback,
    /// 文字の分析。
    Analyzer,
    /// 書体の集まり。
    Collection,
    /// 書体の家族。
    Family,
    /// 書体の一覧。
    List,
    /// 書体。
    Font,
    /// 書体の実体。
    FontFace,
    /// 書体のファイル。
    File,
    /// ファイルの読み手。
    Loader,
    /// 地域ごとの文字列。
    Strings,
}

/// IDWriteGdiInterop と IDWriteGdiInterop1。
pub const GDI_INTEROP: [[u8; 16]; 2] = [guid(0x1EDD9491_9853_4299_898F_6432983B6F3A), guid(0x4556BE70_3ABD_4F70_90BE_421780A6F515)];

/// IDWriteInlineObject。
pub const INLINE_OBJECT: [[u8; 16]; 1] = [guid(0x8339FDE3_106F_47AB_8373_1C6295EB10B3)];

/// IDWriteFactory から IDWriteFactory7。
pub const FACTORY: [[u8; 16]; 8] = [
    guid(0xB859EE5A_D838_4B5B_A2E8_1ADC7D93DB48),
    guid(0x30572F99_DAC6_41DB_A16E_0486307E606A),
    guid(0x0439FC60_CA44_4994_8DEE_3A9AF7B732EC),
    guid(0x9A1B41C3_D3BB_466A_87FC_FE67556A3B65),
    guid(0x4B0B5BD3_0797_4549_8AC5_FE915CC53856),
    guid(0x958DB99A_BE2A_4F09_AF7D_65189803D1D3),
    guid(0xF3744D80_21F7_42EB_B35D_995BC72FC223),
    guid(0x35D0E0B3_9076_4D2E_A016_A91B568A06B4),
];

/// IDWriteTextFormat から IDWriteTextFormat3。
pub const TEXT_FORMAT: [[u8; 16]; 4] = [
    guid(0x9C906818_31D7_4FD3_A151_7C5E225DB55A),
    guid(0x5F174B49_0D8B_4CFB_8BCA_F1CCE9D06C67),
    guid(0xF67E0EDD_9E3D_4ECC_8C32_4183253DFE70),
    guid(0x6D3B5641_E550_430D_A85B_B7BF48A93427),
];

/// IDWriteTextLayout から IDWriteTextLayout4。
pub const TEXT_LAYOUT: [[u8; 16]; 5] = [
    guid(0x53737037_6D14_410B_9BFE_0B182BB70961),
    guid(0x9064D822_80A7_465C_A986_DF65F78B8FEB),
    guid(0x1093C18F_8D5E_43F0_B064_0917311B525E),
    guid(0x07DDCD52_020E_4DE8_AC33_6C953D83F92D),
    guid(0x05A9BF42_223F_4441_B5FB_8263685F55E9),
];

/// IDWriteRenderingParams から IDWriteRenderingParams3。
pub const RENDERING_PARAMS: [[u8; 16]; 4] = [
    guid(0x2F0DA53A_2ADD_47CD_82EE_D9EC34688E75),
    guid(0x94413CF4_A6FC_4248_8B50_6674348FCAD3),
    guid(0xF9D711C3_9777_40AE_87E8_3E5AF9BF0948),
    guid(0xB7924BAA_391B_412A_8C5C_E44CC2D867DC),
];

/// IDWriteTextAnalyzer から IDWriteTextAnalyzer2。
pub const TEXT_ANALYZER: [[u8; 16]; 3] = [guid(0xB7E6163E_7F46_43B4_84B3_E4E6249C365D), guid(0x80DAD800_E21F_4E83_96CE_BFCCE500DB7C), guid(0x553A9FF3_5693_4DF7_B52B_74806F7F2EB9)];

/// IDWriteNumberSubstitution。
pub const NUMBER_SUBSTITUTION: [[u8; 16]; 1] = [
    guid(0x14885CC9_BAB0_4F90_B6ED_5C366A2CD03D),
];

/// IDWriteFontCollection から IDWriteFontCollection3。
pub const FONT_COLLECTION: [[u8; 16]; 4] = [
    guid(0xA84CEE02_3EEA_4EEE_A827_87C1A02A0FCC),
    guid(0x53585141_D9F8_4095_8321_D73CF6BD116C),
    guid(0x514039C6_4617_4064_BF8B_92EA83E506E0),
    guid(0xA4D055A6_F9E3_4E25_93B7_9E309F3AF8E9),
];

/// IDWriteFontList から IDWriteFontList2。
pub const FONT_LIST: [[u8; 16]; 3] = [
    guid(0x1A0D8438_1D97_4EC1_AEF9_A2FB86ED6ACB),
    guid(0xDA20D8EF_812A_4C43_9802_62EC4ABD7ADE),
    guid(0xC0763A34_77AF_445A_B735_08C37B0A5BF5),
];

/// IDWriteFontFamily から IDWriteFontFamily2。
pub const FONT_FAMILY: [[u8; 16]; 3] = [
    guid(0xDA20D8EF_812A_4C43_9802_62EC4ABD7ADD),
    guid(0xDA20D8EF_812A_4C43_9802_62EC4ABD7ADF),
    guid(0x3ED49E77_A398_4261_B9CF_C126C2131EF3),
];

/// IDWriteFont から IDWriteFont3 (IDWriteFont3 は IDWriteFont2 と同じ IID)。
pub const FONT: [[u8; 16]; 3] = [
    guid(0xACD16696_8C14_4F5D_877E_FE3FC1D32737),
    guid(0xACD16696_8C14_4F5D_877E_FE3FC1D32738),
    guid(0x29748ED6_8C9C_4A6A_BE0B_D912E8538944),
];

/// IDWriteFontFace から IDWriteFontFace7。
pub const FONT_FACE: [[u8; 16]; 8] = [
    guid(0x5F49804D_7024_4D43_BFA9_D25984F53849),
    guid(0xA71EFDB4_9FDB_4838_AD90_CFC3BE8C3DAF),
    guid(0xD8B768FF_64BC_4E66_982B_EC8E87F693F7),
    guid(0xD37D7598_09BE_4222_A236_2081341CC1F2),
    guid(0x27F2A904_4EB8_441D_9678_0563F53E3E2F),
    guid(0x98EFF3A5_B667_479A_B145_E2FA5B9FDC29),
    guid(0xC4B1FE1B_6E84_47D5_B54C_A597981B06AD),
    guid(0x3945B85B_BC95_40F7_B72C_8B73BFC7E13B),
];

/// IDWriteFontFaceReference。
pub const FONT_FACE_REFERENCE: [[u8; 16]; 1] = [
    guid(0x5E7FA7CA_DDE3_424C_89F0_9FCD6FED58CD),
];

/// IDWriteFontFile。
pub const FONT_FILE: [[u8; 16]; 1] = [
    guid(0x739D886A_CEF5_47DC_8769_1A8B41BEBBB0),
];

/// IDWriteFontFileLoader と IDWriteLocalFontFileLoader。
pub const FONT_FILE_LOADER: [[u8; 16]; 2] = [
    guid(0x727CAD4E_D6AF_4C9E_8A08_D695B11CAA49),
    guid(0xB2D9F3EC_C9FE_4A11_A2EC_D86208F7C0A2),
];

/// IDWriteLocalizedStrings。
pub const LOCALIZED_STRINGS: [[u8; 16]; 1] = [
    guid(0x08256209_099A_4B34_B86D_C22B110E7771),
];

/// IDWriteFontFallback と IDWriteFontFallback1。
pub const FONT_FALLBACK: [[u8; 16]; 2] = [
    guid(0xEFA008F9_F7A1_48BF_B05C_F224713CC0FF),
    guid(0x2397599D_DD0D_4681_BD6A_F4F31EAADE77),
];

/// `ids` のどれかか。
///
/// # 契約
/// - 後: `ids` に `wanted` があれば真 @kani(dwrite_factory_ids)
fn listed(ids: &[[u8; 16]], wanted: [u8; 16]) -> bool {
    for id in ids {
        if *id == wanted {
            return true;
        }
    }
    false
}

/// 自分のインターフェイスが `ids` で、IUnknown を `unknown` の面で答えるオブジェクトの、照会に答える面。
///
/// # 契約
/// - 拒む: IUnknown と `ids` の他なら `None`
/// - 後: IUnknown は `unknown`、`ids` はどれも主な面 @kani(dwrite_factory_ids) @kani(dwrite_format_ids) @kani(dwrite_params_ids) @kani(dwrite_substitution_ids)
#[must_use]
pub fn face_in(ids: &[[u8; 16]], unknown: Face, wanted: [u8; 16]) -> Option<Face> {
    if wanted == IID_IUNKNOWN {
        Some(unknown)
    } else if listed(ids, wanted) {
        Some(Face::Main)
    } else {
        None
    }
}

/// 工場の照会に答える面。
///
/// # 契約
/// - 拒む: IUnknown と工場の IID の他なら `None`
/// - 後: IUnknown は自分だけの面、どの版の工場も同じ面 @kani(dwrite_factory_ids) @test(sake::guests dwfactory::the_default_host_matches_windows)
#[must_use]
pub fn factory_face(wanted: [u8; 16]) -> Option<Face> {
    face_in(&FACTORY, Face::Unknown, wanted)
}

/// 答える面が無ければ E_NOINTERFACE。
///
/// # 契約
/// - 拒む: 面が無ければ E_NOINTERFACE
/// - 後: 在る面 @kani(dwrite_family_ids)
fn or_none(face: Option<Face>) -> Result<Face, u32> {
    face.ok_or(E_NOINTERFACE)
}

/// 家族の照会に答える面。
///
/// # 契約
/// - 拒む: 答えるインターフェイスの他なら `None`
/// - 後: 家族のどの版も主な面、一覧のどの版も一覧の面、IUnknown は自分だけの面 @kani(dwrite_family_ids) @test(sake::guests dwobj::the_default_host_matches_windows)
#[must_use]
pub fn family_face(wanted: [u8; 16]) -> Option<Face> {
    if listed(&FONT_LIST, wanted) { Some(Face::List) } else { face_in(&FONT_FAMILY, Face::Unknown, wanted) }
}

/// 書体の実体の照会に答える面。
///
/// # 契約
/// - 拒む: 答えるインターフェイスの他なら `None`
/// - 後: 実体のどの版も IUnknown も主な面、IDWriteFontFaceReference は自分だけの面 @kani(dwrite_face_ids) @test(sake::guests dwobj::the_default_host_matches_windows)
#[must_use]
pub fn font_face_face(wanted: [u8; 16]) -> Option<Face> {
    if listed(&FONT_FACE_REFERENCE, wanted) { Some(Face::Reference) } else { face_in(&FONT_FACE, Face::Main, wanted) }
}

/// レイアウトの照会に答える面。
///
/// # 契約
/// - 拒む: IUnknown と、レイアウトと形式のどの版でもなければ `None`
/// - 後: 形式の版は形式の面、レイアウトの版は主な面、IUnknown は自分だけの面 @kani(dwrite_layout_ids) @test(sake::guests dwlayobj::the_default_host_matches_windows)
#[must_use]
pub fn layout_face(wanted: [u8; 16]) -> Option<Face> {
    if listed(&TEXT_FORMAT, wanted) { Some(Face::Format) } else { face_in(&TEXT_LAYOUT, Face::Unknown, wanted) }
}

/// 種類 `class` の照会に答える面。
///
/// # Errors
/// 答えるインターフェイスの他。
///
/// # 契約
/// - 拒む: 答えるインターフェイスの他なら、書体の実体は E_NOTIMPL、他の種類は E_NOINTERFACE
/// - 後: 自分のインターフェイスはどの版も主な面。工場・形式・家族・文字列・ファイルの読み手の IUnknown は自分だけの面、他の種類の IUnknown は主な面。家族の IDWriteFontList と、書体の実体の IDWriteFontFaceReference は自分だけの面 @test(crate::unknown::tests::every_class_answers_unknown) @test(sake::guests dwfactory::the_default_host_matches_windows) @test(sake::guests dwformat::the_default_host_matches_windows) @test(sake::guests dwparams::the_default_host_matches_windows) @test(sake::guests dwobj::the_default_host_matches_windows)
pub fn face_of(class: Class, wanted: [u8; 16]) -> Result<Face, u32> {
    let (ids, unknown): (&[[u8; 16]], Face) = match class {
        Class::Factory => return or_none(factory_face(wanted)),
        Class::Family => return or_none(family_face(wanted)),
        Class::FontFace => return font_face_face(wanted).ok_or(E_NOTIMPL),
        Class::Format => (&TEXT_FORMAT, Face::Unknown),
        Class::Layout => return or_none(layout_face(wanted)),
        Class::Sign => (&INLINE_OBJECT, Face::Main),
        Class::Params => (&RENDERING_PARAMS, Face::Main),
        Class::Substitution => (&NUMBER_SUBSTITUTION, Face::Main),
        Class::Interop => (&GDI_INTEROP, Face::Main),
        Class::Fallback => (&FONT_FALLBACK, Face::Unknown),
        Class::Analyzer => (&TEXT_ANALYZER, Face::Unknown),
        Class::Collection => (&FONT_COLLECTION, Face::Main),
        Class::List => (&FONT_LIST, Face::Main),
        Class::Font => (&FONT, Face::Main),
        Class::File => (&FONT_FILE, Face::Main),
        Class::Loader => (&FONT_FILE_LOADER, Face::Unknown),
        Class::Strings => (&LOCALIZED_STRINGS, Face::Unknown),
    };
    or_none(face_in(ids, unknown, wanted))
}
