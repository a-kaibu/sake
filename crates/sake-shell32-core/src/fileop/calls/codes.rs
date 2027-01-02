//! `SHFileOperation` の返す番号 (guest/shfileop.golden・guest/shfileop2.golden)。

/// 無いファイル (ERROR_FILE_NOT_FOUND)。
pub(super) const MISSING: u32 = 0x02;
/// ディレクトリを在るファイルへ写したとき (ERROR_INVALID_HANDLE)。
pub(super) const DIRECTORY_ONTO_FILE: u32 = 0x06;
/// ERROR_INVALID_PARAMETER。
pub(super) const INVALID: u32 = 0x57;
/// DE_SAMEFILE。
pub(super) const SAME_FILE: u32 = 0x71;
/// DE_MANYSRC1DEST。
pub(super) const MANY_SOURCES: u32 = 0x72;
/// DE_DIFFDIR (別のディレクトリへ名前を変える)。
pub(super) const OTHER_DIRECTORY: u32 = 0x73;
/// DE_DESTSUBTREE (ディレクトリを自分の中へ写すか移す)。
pub(super) const INTO_ITSELF: u32 = 0x76;
/// 移す先の置き換えるファイルを開いたハンドルが塞いでいるとき (DE_ACCESSDENIEDSRC)。
pub(super) const HELD_REPLACED: u32 = 0x78;
/// 写しの先を開いたハンドルが塞いでいるとき (DE_INVALIDFILES)。
pub(super) const HELD_TARGET: u32 = 0x7C;
/// 名前に使えない文字 (ERROR_INVALID_NAME)。ワイルドカードの行き先。
pub(super) const INVALID_NAME: u32 = 0x7B;
/// DE_DESTSAMETREE (ディレクトリを在る場所へ写すか移す)。
pub(super) const SAME_DIRECTORY: u32 = 0x7D;
/// ディレクトリを在るファイルへ移すとき。
pub(super) const MOVE_ONTO_FILE: u32 = 0x7E;
/// 名前を避ける旗で、ディレクトリを自分の中へ移すとき。
pub(super) const MOVE_INTO_ITSELF: u32 = 0x85;
/// ディレクトリでない名前を区切りで終えた行き先 (ERROR_DIRECTORY)。
pub(super) const NOT_A_DIRECTORY: u32 = 0x10B;
