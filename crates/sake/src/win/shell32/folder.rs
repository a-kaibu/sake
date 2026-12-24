//! 特別なフォルダーの表と、UTF-16 の道筋を返す関数 (shell32 の `SHGetKnownFolderPath`・`SHGetFolderPathW`)。
//!
//! Windows 実機 (guest/folderw.golden) で測った。
//! - 利用者のフォルダーは `C:\Users\<利用者>\…`。利用者の名前は機械ごとなので、sake の利用者は `sake` とする。
//! - 成功した後の最後のエラーは [`Lookups::after`] (guest/oncefolder*.golden)。フォルダーの組ごとに、プロセスの初めの問い合わせ
//!   だけが 0 で、以後は ERROR_NO_TOKEN になる。
//! - 知らない GUID は ERROR_FILE_NOT_FOUND の HRESULT で、道筋に NULL を書いて最後のエラーを 0 にする。知らない CSIDL は
//!   E_INVALIDARG で、入れ物にも最後のエラーにも触れない。

use crate::win::handles::Handle as KernelHandle;
use crate::win::user32::Hwnd;
use crate::win::args::{Csidl, Flags};
use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::Shell32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::shell32::{Shell32, needs};

/// 特別なフォルダーの関数。
pub static APIS: [Api; 2] = [
    api!(Shell32, "SHGetKnownFolderPath", sh_get_known_folder_path, loads FolderPath),
    api!(Shell32, "SHGetFolderPathW", sh_get_folder_path_w, loads FolderPath),
];

/// 知らない CSIDL の答え。
const E_INVALIDARG: u32 = 0x8007_0057;
/// 知らない GUID の答え (HRESULT_FROM_WIN32(ERROR_FILE_NOT_FOUND))。
const NOT_FOUND: u32 = 0x8007_0002;
/// CSIDL_FLAG_CREATE と KF_FLAG_CREATE。
const CREATE: u32 = 0x8000;
/// 既定の道筋 (SHGFP_TYPE_DEFAULT)。
const TYPE_DEFAULT: u32 = 1;
/// 測った道筋の種類の最も大きい値 (SHGFP_TYPE_CURRENT は 0、2 は 0 と同じ)。
const TYPE_MOST: u32 = 2;
/// CSIDL の番号の部分 (他は旗)。
const NUMBER: u32 = 0xFF;
/// Windows に無い、測った CSIDL の番号。
const UNKNOWN_NUMBER: u32 = 0x7F;
/// Windows に無い、測った GUID。
const UNKNOWN_ID: [u32; 4] = [1, 2, 3, 4];
/// 成功 (S_OK)。
const S_OK: u32 = 0;

/// 道筋の分かっている特別なフォルダー。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Folder {
    /// 文書。
    Documents,
    /// 機械をまたぐ利用者のデータ。
    Roaming,
    /// この機械の利用者のデータ。
    Local,
    /// 権限の低いプロセスの利用者のデータ。
    LocalLow,
    /// 利用者のフォルダー。
    Profile,
    /// 全員のデータ。
    ProgramData,
    /// Windows のフォルダー。
    Windows,
    /// Windows のシステムのフォルダー。
    System,
}

impl Folder {
    /// CSIDL の番号 (旗を除く) のフォルダー。
    ///
    /// # 契約
    /// - 拒む: 道筋を測っていない番号は `None`
    /// - 後: 番号のフォルダー @kani(shell32_folder_numbers) @test(sake::guests folderw::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[must_use]
    #[flux_rs::spec(fn(u32) -> Option<Folder>)]
    pub(super) const fn of_csidl(csidl: u32) -> Option<Folder> {
        match csidl {
            0x05 => Some(Folder::Documents),
            0x1A => Some(Folder::Roaming),
            0x1C => Some(Folder::Local),
            0x23 => Some(Folder::ProgramData),
            0x24 => Some(Folder::Windows),
            0x25 => Some(Folder::System),
            0x28 => Some(Folder::Profile),
            _ => None,
        }
    }

    /// FOLDERID の GUID (四つの語) のフォルダー。
    ///
    /// # 契約
    /// - 拒む: 道筋を測っていない GUID は `None`
    /// - 後: GUID のフォルダー @test(sake::guests folderw::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: GUID はどの値でも (表を引くだけ)
    #[must_use]
    #[flux_rs::spec(fn([u32; _]) -> Option<Folder>)]
    const fn of_id(id: [u32; 4]) -> Option<Folder> {
        match id {
            [0xA520_A1A4, 0x4FF6_1780, 0x7316_18BD, 0x16AF_C543] => Some(Folder::LocalLow),
            [0xFDD3_9AD0, 0x46AF_238F, 0x856C_B4AD, 0xC769_0348] => Some(Folder::Documents),
            [0x3EB6_85DB, 0x4CF6_65F9, 0xEFE3_3AA0, 0x3D9F_7265] => Some(Folder::Roaming),
            [0xF1B3_2785, 0x4FCF_6FBA, 0x8E7B_559D, 0x9170_157F] => Some(Folder::Local),
            _ => None,
        }
    }

    /// C: の根からの部分。
    ///
    /// # 契約
    /// - 後: 根からの部分 @test(sake::guests folderw::the_default_host_matches_windows)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> &[&str])]
    pub(super) const fn parts(self) -> &'static [&'static str] {
        match self {
            Folder::Documents => &["Users", "sake", "Documents"],
            Folder::Roaming => &["Users", "sake", "AppData", "Roaming"],
            Folder::Local => &["Users", "sake", "AppData", "Local"],
            Folder::LocalLow => &["Users", "sake", "AppData", "LocalLow"],
            Folder::Profile => &["Users", "sake"],
            Folder::ProgramData => &["ProgramData"],
            Folder::Windows => &["Windows"],
            Folder::System => &["Windows", "system32"],
        }
    }

    /// 完全な道筋 (ASCII の字だけ)。
    ///
    /// # 契約
    /// - 後: `C:` に [`Folder::parts`] を `\` で足した道筋 @test(sake::guests krkrpaths::the_default_host_matches_windows)
    #[must_use]
    pub(super) fn path(self) -> String {
        let mut path = String::from("C:");
        for part in self.parts() {
            path.push('\\');
            path.push_str(part);
        }
        path
    }

    /// 尋ねると覚えるフォルダーの組: 自分の組 (初めかどうかを決める) と、一緒に覚える組。
    ///
    /// # 契約
    /// - 後: 一つ目は自分の組だけの印。二つ目はそれを含む (文書とデータは利用者の組も、LocalLow はその両方も) @kani(shell32_folder_errors) @test(sake::guests oncefolderd::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 組の印は型ごとに決まる値 (証明は shell32_folder_errors)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> (u8, u8))]
    const fn groups(self) -> (u8, u8) {
        match self {
            Folder::ProgramData => (COMMON, COMMON),
            Folder::Windows => (WINDOWS, WINDOWS),
            Folder::System => (SYSTEM, SYSTEM),
            Folder::Profile => (PROFILE, PROFILE),
            Folder::Documents | Folder::Roaming | Folder::Local => (PERSONAL, PERSONAL | PROFILE),
            Folder::LocalLow => (LOW, LOW | PERSONAL | PROFILE),
        }
    }
}

/// 全員のデータの組。
const COMMON: u8 = 1;
/// Windows のフォルダーの組。
const WINDOWS: u8 = 2;
/// Windows のシステムのフォルダーの組。
const SYSTEM: u8 = 4;
/// 利用者のフォルダーの組。
const PROFILE: u8 = 8;
/// 文書と利用者のデータの組。
const PERSONAL: u8 = 16;
/// LocalLow の組。
const LOW: u8 = 32;

/// 道筋の尋ね方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Asked {
    /// 今の道筋。
    Current,
    /// 作る指定 (CSIDL_FLAG_CREATE・KF_FLAG_CREATE)。
    Create,
    /// 既定の道筋 (SHGFP_TYPE_DEFAULT)。
    Default,
}

/// プロセスがこれまでに尋ねたフォルダーの組 ([`Folder::groups`])。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::win) struct Lookups(u8);

impl Lookups {
    /// VerQueryValueA・W が、名前を版の情報の子の名前と比べた (guest/krkrpaths.golden。比べる子が無ければ変わらない、
    /// guest/oncefolderq.golden)。
    ///
    /// # 契約
    /// - 後: 文書と利用者のデータの組を尋ねたことになる @test(sake::guests krkrpaths::the_default_host_matches_windows)
    /// - 変える: self
    #[flux_rs::spec(fn(&mut Lookups))]
    pub(in crate::win) const fn names_compared(&mut self) {
        self.0 |= PERSONAL;
    }

    /// フォルダー `folder` を `asked` で尋ねて、成功した後の最後のエラー。
    ///
    /// # 契約
    /// - 後: 作る指定なら ERROR_ALREADY_EXISTS、既定の道筋は 0。他は、フォルダーの組の初めの問い合わせなら 0、以後は ERROR_NO_TOKEN。尋ねた組を覚える @kani(shell32_folder_errors) @test(sake::guests folderw::the_default_host_matches_windows) @test(sake::guests oncefolderd::the_default_host_matches_windows)
    /// - 変える: self
    #[flux_rs::spec(fn(&mut Lookups, Folder, Asked) -> WinError)]
    pub(super) const fn after(&mut self, folder: Folder, asked: Asked) -> WinError {
        let (own, all) = folder.groups();
        let first = self.0 & own == 0;
        self.0 |= all;
        match asked {
            Asked::Create => WinError::ALREADY_EXISTS,
            Asked::Current if !first => WinError::NO_TOKEN,
            Asked::Current | Asked::Default => WinError::SUCCESS,
        }
    }
}

/// フォルダー `folder` を `asked` で尋ねた後の始末: 記憶域にフォルダーがあるようにして、最後のエラーを決める。
///
/// # 契約
/// - 拒む: フォルダーを作れない記憶域は `End`
/// - 後: 記憶域にフォルダーがあり、最後のエラーは [`Lookups::after`] @test(sake::guests folderw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — フォルダーを作った後で最後のエラーを書く途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Shell32>, Folder, Asked) -> Result<(), End>)]
pub(super) fn found(ctx: &mut Ctx<'_, '_, Shell32>, folder: Folder, asked: Asked) -> Result<(), End> {
    needs::present(ctx, folder.parts())?;
    let error = ctx.dll_mut().lookups.after(folder, asked);
    ctx.set_last_error(error)
}

/// フォルダー `folder` の道筋の、終わりの 0 を付けた UTF-16 のバイト列。
///
/// # 契約
/// - 後: [`Folder::path`] の UTF-16 (リトルエンディアン) と終わりの 0 @test(sake::guests folderw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らず、返すのは道筋のバイト
#[flux_rs::spec(fn(Folder) -> Vec<u8>)]
fn wide(folder: Folder) -> Vec<u8> {
    folder.path().encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()
}

/// `SHGetKnownFolderPath(GUID, 旗, トークン, 出力先)`。
///
/// # 契約
/// - 拒む: 測っていない GUID、KF_FLAG_CREATE の他の旗、NULL でないトークン、読めない GUID、書けない出力先、取れないヒープは `End`
/// - 後: 道筋を CoTaskMemFree で返せるブロックに書いて出力先に番地を書き、S_OK。知らない GUID は出力先に NULL を書いて [`NOT_FOUND`]、最後のエラーは 0 @test(sake::guests folderw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ブロックを取った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (Va, Flags, KernelHandle, Va)) -> Result<Reply, End>)]
fn sh_get_known_folder_path(ctx: &mut Ctx<'_, '_, Shell32>, (id, flags, token, out): (Va, Flags, KernelHandle, Va)) -> Result<Reply, End> {
    const API: &str = "SHGetKnownFolderPath";
    if token.0 != 0 {
        return Err(unsupported(API, Shell32Case::FolderToken));
    }
    if flags.0 & !CREATE != 0 {
        return Err(unsupported(API, Shell32Case::FolderFlags));
    }
    let id = abi::read_value::<[u32; 4]>(ctx.process(), ctx.env(), id).or_unsupported(API, Shell32Case::UnreadableFolderId)?;
    let Some(folder) = Folder::of_id(id) else {
        if id != UNKNOWN_ID {
            return Err(unsupported(API, Shell32Case::UnmeasuredFolder));
        }
        abi::write_u32(ctx.process(), ctx.env(), out, 0).or_unsupported(API, Shell32Case::UnwritableOut)?;
        ctx.set_last_error(WinError::SUCCESS)?;
        return Ok(Reply::Return(NOT_FOUND));
    };
    super::itemlist::give(ctx, API, &wide(folder), out)?;
    found(ctx, folder, if flags.0 == CREATE { Asked::Create } else { Asked::Current })?;
    Ok(Reply::Return(S_OK))
}

/// `SHGetFolderPathW(持ち主, CSIDL と旗, トークン, 道筋の種類, 入れ物)`。
///
/// # 契約
/// - 拒む: 測っていない番号、CSIDL_FLAG_CREATE の他の旗、2 を超える道筋の種類、NULL でないトークン、書けない入れ物は `End`
/// - 後: 道筋と終わりの 0 を入れ物に書いて S_OK。知らない番号は入れ物にも最後のエラーにも触れずに E_INVALIDARG @test(sake::guests folderw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 道筋を書いた後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (Hwnd, Csidl, KernelHandle, Flags, Va)) -> Result<Reply, End>)]
fn sh_get_folder_path_w(ctx: &mut Ctx<'_, '_, Shell32>, (_owner, csidl, token, kind, path): (Hwnd, Csidl, KernelHandle, Flags, Va)) -> Result<Reply, End> {
    const API: &str = "SHGetFolderPathW";
    if token.0 != 0 {
        return Err(unsupported(API, Shell32Case::FolderToken));
    }
    let flags = csidl.0 & !NUMBER;
    if flags & !CREATE != 0 || kind.0 > TYPE_MOST {
        return Err(unsupported(API, Shell32Case::FolderFlags));
    }
    let Some(folder) = Folder::of_csidl(csidl.0 & NUMBER) else {
        return if csidl.0 & NUMBER == UNKNOWN_NUMBER { Ok(Reply::Return(E_INVALIDARG)) } else { Err(unsupported(API, Shell32Case::UnmeasuredFolder)) };
    };
    abi::write_bytes(ctx.process(), ctx.env(), path, &wide(folder)).or_unsupported(API, Shell32Case::UnwritableBuffer)?;
    let asked = if flags == CREATE { Asked::Create } else if kind.0 == TYPE_DEFAULT { Asked::Default } else { Asked::Current };
    found(ctx, folder, asked)?;
    Ok(Reply::Return(S_OK))
}

#[cfg(kani)]
mod proofs;
