//! `SHGetFileInfoA` の属性と旗から決まる呼び出しの種類 (guest/shdir.golden、guest/shinfo.golden)。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// FILE_ATTRIBUTE_DIRECTORY。
pub const DIRECTORY: u32 = 0x10;
/// FILE_ATTRIBUTE_NORMAL。
const NORMAL: u32 = 0x80;
/// SHGFI_SMALLICON。
const SMALL_ICON: u32 = 0x0001;
/// SHGFI_OPENICON。
const OPEN_ICON: u32 = 0x0002;
/// SHGFI_USEFILEATTRIBUTES。
const USE_ATTRIBUTES: u32 = 0x0010;
/// SHGFI_DISPLAYNAME。
const DISPLAY_NAME: u32 = 0x0200;
/// SHGFI_TYPENAME。
const TYPE_NAME: u32 = 0x0400;
/// SHGFI_ATTRIBUTES。
const ATTRIBUTES: u32 = 0x0800;
/// SHGFI_ICONLOCATION。
const ICON_LOCATION: u32 = 0x1000;
/// SHGFI_EXETYPE。
const EXE_TYPE: u32 = 0x2000;

/// ディレクトリのアイコンの番号。
pub const DIRECTORY_ICON: i32 = -3;
/// 空の名前のアイコンの番号。
pub const EMPTY_ICON: i32 = -1033;

/// 名前の型を何から決めるか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// 属性だけ (SHGFI_USEFILEATTRIBUTES)。`true` はディレクトリ。
    Attributes(bool),
    /// 在るもの。
    File,
}

/// 表示する名前と型の名前を問う呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Named {
    /// 型を何から決めるか。
    pub source: Source,
    /// SHGFI_DISPLAYNAME。
    pub display: bool,
    /// SHGFI_TYPENAME。
    pub kind: bool,
    /// SHGFI_ATTRIBUTES。
    pub attributes: bool,
}

/// 測った呼び出しの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    /// 属性だけからアイコンの在る所を答える (この番号)。
    Location(i32),
    /// 在るものを見てアイコンの在る所を答える。
    Existing,
    /// 何も問わない (空の表示する名前と型の名前を書き、最後のエラーは ERROR_INVALID_PARAMETER)。
    Blank,
    /// 表示する名前と型の名前。
    Named(Named),
    /// 実行形式の種類 ([`super::exe`])。
    ExeType,
    /// 属性だけから属性を問う (属性 0 を書き、最後のエラーは ERROR_FILE_NOT_FOUND)。
    NoAttributes,
}

/// 呼び出しの引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Query {
    /// dwFileAttributes。
    pub attributes: u32,
    /// uFlags。
    pub flags: u32,
    /// pszPath が空か。
    pub empty: bool,
}

/// 呼び出し `query` の種類。
///
/// # 契約
/// - 拒む: アイコンのハンドル・一覧の番号を問う旗、測っていない組の実行形式の種類を問う旗、SHGFI_USEFILEATTRIBUTES のときの 0・ディレクトリ・NORMAL でない属性、名前が要るのに空の名前なら `None`
/// - 後: 旗の組の種類 @test(prop_only_the_measured_requests_are_taken) @kani(shell_file_info_request)
#[must_use]
pub const fn request(query: Query) -> Option<Request> {
    let Query { attributes, flags, empty } = query;
    const LOCATED: u32 = ICON_LOCATION | USE_ATTRIBUTES;
    const SMALL: u32 = LOCATED | SMALL_ICON;
    const OPEN: u32 = LOCATED | OPEN_ICON;
    const BY_ATTRIBUTES: u32 = EXE_TYPE | USE_ATTRIBUTES;
    const ALL: u32 = EXE_TYPE | DISPLAY_NAME | TYPE_NAME;
    const ASKED_ATTRIBUTES: u32 = USE_ATTRIBUTES | ATTRIBUTES;
    match (attributes, flags, empty) {
        (DIRECTORY, LOCATED | SMALL | OPEN, false) => Some(Request::Location(DIRECTORY_ICON)),
        (DIRECTORY, LOCATED, true) => Some(Request::Location(EMPTY_ICON)),
        (0 | DIRECTORY, ICON_LOCATION, false) => Some(Request::Existing),
        (0, ATTRIBUTES, true) => named(0, ATTRIBUTES),
        _ if empty => None,
        (0 | DIRECTORY | NORMAL, ASKED_ATTRIBUTES, false) => Some(Request::NoAttributes),
        (0 | DIRECTORY | NORMAL, 0 | USE_ATTRIBUTES, false) | (NORMAL, BY_ATTRIBUTES, false) => Some(Request::Blank),
        (0, EXE_TYPE, false) => Some(Request::ExeType),
        // 名前も問うときは、実行形式の種類の旗は答えを変えない。
        (0, ALL, false) => named(0, DISPLAY_NAME | TYPE_NAME),
        _ => named(attributes, flags),
    }
}

/// 表示する名前か型の名前か属性を問う旗の組。
const fn named(attributes: u32, flags: u32) -> Option<Request> {
    if flags & !(USE_ATTRIBUTES | DISPLAY_NAME | TYPE_NAME | ATTRIBUTES) != 0 || flags & (DISPLAY_NAME | TYPE_NAME | ATTRIBUTES) == 0 {
        return None;
    }
    let source = if flags & USE_ATTRIBUTES != 0 {
        match attributes {
            0 | NORMAL => Source::Attributes(false),
            DIRECTORY => Source::Attributes(true),
            _ => return None,
        }
    } else {
        Source::File
    };
    Some(Request::Named(Named { source, display: flags & DISPLAY_NAME != 0, kind: flags & TYPE_NAME != 0, attributes: flags & ATTRIBUTES != 0 }))
}
