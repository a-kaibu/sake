//! 特別なフォルダーの ITEMIDLIST (shell32 の `SHGetSpecialFolderLocation`・`SHGetPathFromIDListA`)。
//!
//! Windows 実機 (guest/shfolder.golden) で測った:
//! - SHGetSpecialFolderLocation は CSIDL_PERSONAL を項目 1 つ、CSIDL_APPDATA と CSIDL_LOCAL_APPDATA を項目 6 つ
//!   (コンピューター・ドライブ・Users・利用者・AppData・Roaming か Local) の ITEMIDLIST にし、IMalloc で返せる
//!   ブロック (DidAlloc が 1) に置いて S_OK、最後のエラーを 0 にする。知らない番号 0x7F は出力を NULL にして
//!   E_INVALIDARG、出力先が NULL なら E_INVALIDARG。どちらも最後のエラーは変えない。
//! - SHGetPathFromIDListA は道筋を書いて TRUE、最後のエラーを 0 にする。NULL の ITEMIDLIST は入れ物の先頭を 0 にして
//!   FALSE、最後のエラーは変えない。
//!
//! 項目の中身 (SHITEMID の abID) は Windows では機械と利用者ごとに違い、決まった形を持たない (shell の名前空間の
//! 拡張ごとの形)。sake は利用者 `sake` の道筋を、項目の数を測った数に合わせて [`encode`] の形で書き、
//! SHGetPathFromIDListA はその形だけを読む。

#[cfg(kani)]
mod proofs;

use crate::win::user32::Hwnd;
use crate::win::args::{Csidl};
use crate::win::cases::Shell32Case;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::error::WinError;
use crate::win::Reply;
use crate::end::End;
use crate::guest::Va;
use crate::win::ctx::Ctx;
use crate::win::shell32::Shell32;

/// ITEMIDLIST の関数。
pub static APIS: [Api; 2] = [
    api!(Shell32, "SHGetSpecialFolderLocation", sh_get_special_folder_location, loads FolderList),
    api!(Shell32, "SHGetPathFromIDListA", typed sh_get_path_from_id_list_a),
];

/// 文書のフォルダー (CSIDL_PERSONAL)。
const CSIDL_PERSONAL: u32 = 5;
/// 利用者ごとのアプリケーションのデータ (CSIDL_APPDATA)。
const CSIDL_APPDATA: u32 = 0x1A;
/// 機械に置くアプリケーションのデータ (CSIDL_LOCAL_APPDATA)。
const CSIDL_LOCAL_APPDATA: u32 = 0x1C;
/// 32 ビットの実行ファイルのプログラムのフォルダー (CSIDL_PROGRAM_FILES)。
const CSIDL_PROGRAM_FILES: u32 = 0x26;
/// 測った知らない番号。
const UNKNOWN_FOLDER: u32 = 0x7F;
/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;
/// sake の項目の印 (SHITEMID の大きさの後の 2 バイト)。
const MARK: [u8; 2] = *b"sk";
/// 読む項目の数の上限 (sake の項目は多くても 6 つ)。
const MOST_ITEMS: usize = 16;

/// sake の項目の種類 (印の後の 1 バイト)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// 道筋の全体 (CSIDL_PERSONAL の 1 つの項目)。
    Whole = 1,
    /// コンピューター (文字を持たない)。
    Computer = 2,
    /// ドライブ (`C:`)。
    Drive = 3,
    /// ディレクトリの名前。
    Name = 4,
}

impl Kind {
    /// 種類のバイト ([`kind_of`] の逆)。
    ///
    /// # 契約
    /// - 後: `kind_of(k.byte()) == Some(k)` @kani(shell_item_kinds)
    ///
    /// 篩型で絞らない: 種類はどれでも (表を引くだけ)
    #[flux_rs::spec(fn(Kind) -> u8)]
    #[must_use]
    pub const fn byte(self) -> u8 {
        match self {
            Kind::Whole => 1,
            Kind::Computer => 2,
            Kind::Drive => 3,
            Kind::Name => 4,
        }
    }
}

/// 種類のバイト `byte` の種類。
///
/// # 契約
/// - 拒む: 1 から 4 でなければ `None`
/// - 後: その種類 @kani(shell_item_kinds)
///
/// 篩型で絞らない: バイトはどの値でも (表と比べるだけ)
#[flux_rs::spec(fn(u8) -> Option<Kind>)]
pub const fn kind_of(byte: u8) -> Option<Kind> {
    match byte {
        1 => Some(Kind::Whole),
        2 => Some(Kind::Computer),
        3 => Some(Kind::Drive),
        4 => Some(Kind::Name),
        _ => None,
    }
}

/// 特別なフォルダー `folder` の項目の並び (種類と文字)。
///
/// # 契約
/// - 拒む: CSIDL_PERSONAL・CSIDL_APPDATA・CSIDL_LOCAL_APPDATA でなければ `None`
/// - 後: CSIDL_PERSONAL は道筋の全体の 1 つ、他はコンピューター・ドライブ・Users・sake・AppData・Roaming か Local の 6 つ (guest/shfolder.golden の items) @test(sake::guests shfolder::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表と比べるだけ)
#[flux_rs::spec(fn(u32) -> Option<&[(Kind, &[u8])]>)]
const fn folder_items(folder: u32) -> Option<&'static [(Kind, &'static [u8])]> {
    const ROAMING: [(Kind, &[u8]); 6] = [(Kind::Computer, b""), (Kind::Drive, b"C:"), (Kind::Name, b"Users"), (Kind::Name, b"sake"), (Kind::Name, b"AppData"), (Kind::Name, b"Roaming")];
    const LOCAL: [(Kind, &[u8]); 6] = [(Kind::Computer, b""), (Kind::Drive, b"C:"), (Kind::Name, b"Users"), (Kind::Name, b"sake"), (Kind::Name, b"AppData"), (Kind::Name, b"Local")];
    const PERSONAL: [(Kind, &[u8]); 1] = [(Kind::Whole, b"C:\\Users\\sake\\Documents")];
    const PROGRAM_FILES: [(Kind, &[u8]); 3] = [(Kind::Computer, b""), (Kind::Drive, b"C:"), (Kind::Name, b"Program Files (x86)")];
    match folder {
        CSIDL_PROGRAM_FILES => Some(&PROGRAM_FILES),
        CSIDL_PERSONAL => Some(&PERSONAL),
        CSIDL_APPDATA => Some(&ROAMING),
        CSIDL_LOCAL_APPDATA => Some(&LOCAL),
        _ => None,
    }
}

/// 項目の並び `items` の ITEMIDLIST のバイト (各項目は大きさの 2 バイト・印・種類・文字、終わりに 0 の 2 バイト)。
///
/// # 契約
/// - 拒む: 5 + 文字の長さが 65535 を越える項目があれば `None`
/// - 後: 各項目の大きさは 5 + 文字の長さ、終わりは 0 の 2 バイト @test(sake::guests shfolder::the_default_host_matches_windows)
///
/// 篩型で絞らない: 並びはどの長さでも (写すだけ)
#[flux_rs::spec(fn(&[(Kind, &[u8])]) -> Option<Vec<u8>>)]
fn encode(items: &[(Kind, &[u8])]) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    for &(kind, text) in items {
        let size = u16::try_from(text.len().checked_add(5)?).ok()?;
        bytes.extend_from_slice(&size.to_le_bytes());
        bytes.extend_from_slice(&MARK);
        bytes.push(kind.byte());
        bytes.extend_from_slice(text);
    }
    bytes.extend_from_slice(&[0, 0]);
    Some(bytes)
}

/// 項目 `item` (大きさの 2 バイトを除く) の道筋への足し方を `path` に施す。
///
/// # 契約
/// - 拒む: sake の印と種類で始まらなければ `None` (`path` は変えない)
/// - 後: 全体はその道筋、ドライブはその名前と `\`、名前は (前が `\` で終わらなければ `\` を挟んで) その名前を足す。コンピューターは何も足さない @kani(shell_item_kinds)
/// - 変える: path
///
/// 篩型で絞らない: 項目はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&mut Vec<u8>, &[u8]) -> Option<()>)]
pub fn append_item(path: &mut Vec<u8>, item: &[u8]) -> Option<()> {
    let (Some(&m0), Some(&m1), Some(&kind), Some(text)) = (item.first(), item.get(1), item.get(2), item.get(3..)) else { return None };
    if [m0, m1] != MARK {
        return None;
    }
    match kind_of(kind)? {
        Kind::Whole => path.extend_from_slice(text),
        Kind::Computer => {}
        Kind::Drive => {
            path.extend_from_slice(text);
            path.push(b'\\');
        }
        Kind::Name => {
            if path.last().is_some_and(|last| *last != b'\\') {
                path.push(b'\\');
            }
            path.extend_from_slice(text);
        }
    }
    Some(())
}

/// `bytes` を CoTaskMemFree で返せる新しいブロックに書き、出力先 `out` に番地を書く。`api` は拒むときの名前。
///
/// # 契約
/// - 拒む: 取れないヒープ、ブロックの大きさにできない `bytes`、書けないブロックか出力先なら `End`
/// - 後: 出力先の番地のブロックが `bytes` を持つ @test(sake::guests shfolder::the_default_host_matches_windows) @test(sake::guests folderw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ブロックを取った後で書く途中で止まる
///
/// 篩型で絞らない: 出力先と中身はどの値でも (ゲストのメモリへ書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Shell32>, &str, &[u8], Va) -> Result<(), End>)]
pub(super) fn give(ctx: &mut Ctx<'_, '_, Shell32>, api: &'static str, bytes: &[u8], out: Va) -> Result<(), End> {
    let len = u32::try_from(bytes.len()).map_err(|_| unsupported(api, Shell32Case::HeapExhausted))?;
    let block = super::needs::heap_block(ctx, len)?.ok_or(unsupported(api, Shell32Case::HeapExhausted))?;
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(block), bytes).or_unsupported(api, Shell32Case::UnwritableBuffer)?;
    abi::write_u32(ctx.process(), ctx.env(), out, block).or_unsupported(api, Shell32Case::UnwritableOut)
}

/// `SHGetSpecialFolderLocation(持ち主, 番号, 出力先)`。
///
/// # 契約
/// - 拒む: [`folder_items`] の他で 0x7F でもない番号 (Windows で測っていない)、取れないヒープかブロックの大きさにできない ITEMIDLIST、書けないブロックか出力先なら `End`
/// - 後: 出力先が NULL なら E_INVALIDARG。0x7F は出力に NULL を書いて E_INVALIDARG (どちらも最後のエラーは変えない)。他は ITEMIDLIST をヒープのブロックに書いて出力に番地を書き、最後のエラーを 0 にして S_OK (guest/shfolder.golden の *.hr・*.idl・unknown・null_out) @test(sake::guests shfolder::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ブロックを取った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (Hwnd, Csidl, Va)) -> Result<Reply, End>)]
fn sh_get_special_folder_location(ctx: &mut Ctx<'_, '_, Shell32>, (_owner, folder, out): (Hwnd, Csidl, Va)) -> Result<Reply, End> {
    const API: &str = "SHGetSpecialFolderLocation";
    if out.get() == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let Some(items) = folder_items(folder.0) else {
        if folder.0 == UNKNOWN_FOLDER {
            abi::write_u32(ctx.process(), ctx.env(), out, 0).or_unsupported(API, Shell32Case::UnwritableOut)?;
            return Ok(Reply::Return(E_INVALIDARG));
        }
        return Err(unsupported(API, Shell32Case::UnmeasuredLocationFolder));
    };
    let bytes = encode(items).ok_or(unsupported(API, Shell32Case::HeapExhausted))?;
    give(ctx, API, &bytes, out)?;
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(0))
}

/// `SHGetPathFromIDListA(ITEMIDLIST, 入れ物)`。
///
/// # 契約
/// - 拒む: 読めない ITEMIDLIST、[`append_item`] の拒む項目か多すぎる項目 (sake が作っていない ITEMIDLIST)、書けない入れ物なら `End`
/// - 後: NULL の ITEMIDLIST は入れ物の先頭に 0 を書いて FALSE、最後のエラーは変えない (guest/shfolder.golden の null_idl)。他は項目を順に [`append_item`] で道筋にして終わりの 0 と書き、最後のエラーを 0 にして TRUE (*.path) @test(sake::guests shfolder::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 道筋を書いた後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (Va, Va)) -> Result<Reply, End>)]
fn sh_get_path_from_id_list_a(ctx: &mut Ctx<'_, '_, Shell32>, (list, buffer): (Va, Va)) -> Result<Reply, End> {
    const API: &str = "SHGetPathFromIDListA";
    if list.get() == 0 {
        abi::write_bytes(ctx.process(), ctx.env(), buffer, &[0]).or_unsupported(API, Shell32Case::UnwritableBuffer)?;
        return Ok(Reply::Return(FALSE));
    }
    let mut path = Vec::new();
    let mut at = list;
    for _ in 0..MOST_ITEMS {
        let head = abi::read_vec(ctx.process(), ctx.env(), at, 2).or_unsupported(API, Shell32Case::UnreadableItemList)?;
        let (Some(&low), Some(&high)) = (head.first(), head.get(1)) else { return Err(unsupported(API, Shell32Case::UnreadableItemList)) };
        let size = u16::from_le_bytes([low, high]);
        if size == 0 {
            path.push(0);
            abi::write_bytes(ctx.process(), ctx.env(), buffer, &path).or_unsupported(API, Shell32Case::UnwritableBuffer)?;
            ctx.set_last_error(WinError::SUCCESS)?;
            return Ok(Reply::Return(TRUE));
        }
        let body = abi::read_vec(ctx.process(), ctx.env(), at.wrapping_add(2), usize::from(size).saturating_sub(2)).or_unsupported(API, Shell32Case::UnreadableItemList)?;
        append_item(&mut path, &body).ok_or(unsupported(API, Shell32Case::ForeignItemList))?;
        at = at.wrapping_add(u32::from(size));
    }
    Err(unsupported(API, Shell32Case::ForeignItemList))
}
