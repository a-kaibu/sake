//! 特別なフォルダーの表と、UTF-16 の道筋を返す関数 (shell32 の `SHGetKnownFolderPath`・`SHGetFolderPathW`)。
//!
//! Windows 実機 (guest/folderw.golden) で測った。
//! - 利用者のフォルダーは `C:\Users\<利用者>\…`。利用者の名前は機械ごとなので、sake の利用者は `sake` とする。
//! - 成功した後の最後のエラーは [`Lookups::after`] (guest/oncefolder*.golden)。フォルダーの組ごとに、プロセスの初めの問い合わせ
//!   だけが 0 で、以後は ERROR_NO_TOKEN になる。
//! - 知らない GUID は ERROR_FILE_NOT_FOUND の HRESULT で、道筋に NULL を書いて最後のエラーを 0 にする。知らない CSIDL は
//!   E_INVALIDARG で、入れ物にも最後のエラーにも触れない。道筋の無い CSIDL_DRIVES は E_FAIL と最後のエラー 0 (guest/shdir.golden)。
//! - どの問い合わせがどの組を覚えさせるかは、全ての組を新しいプロセスで測った (guest/oncepairs.golden・guest/oncemarks.golden)。

use sake_save::Save;
use sake::win::handles::Handle as KernelHandle;
use sake::win::args::Hwnd;
use sake::win::args::{Csidl, Flags};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, api, unsupported};
use crate::shell32::cases::Shell32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use crate::shell32::{Shell32, needs};
use sake_shell32_core::itemlist::split_csidl;

/// 特別なフォルダーの関数。
pub static APIS: [Api; 3] = [
    api!(Shell32, "SHGetFolderPathA", sh_get_folder_path_a, loads FolderPath),
    api!(Shell32, "SHGetKnownFolderPath", sh_get_known_folder_path, loads FolderPath),
    api!(Shell32, "SHGetFolderPathW", portable sh_get_folder_path_w, loads FolderPath),
];

/// 知らない CSIDL の答え。
const E_INVALIDARG: u32 = 0x8007_0057;
/// 知らない GUID の答え (HRESULT_FROM_WIN32(ERROR_FILE_NOT_FOUND))。
const NOT_FOUND: u32 = 0x8007_0002;
/// CSIDL_FLAG_CREATE と KF_FLAG_CREATE。
pub(super) const CREATE: u32 = 0x8000;
/// 既定の道筋 (SHGFP_TYPE_DEFAULT)。
const TYPE_DEFAULT: u32 = 1;
/// 測った道筋の種類の最も大きい値 (SHGFP_TYPE_CURRENT は 0、2 は 0 と同じ)。
const TYPE_MOST: u32 = 2;
/// Windows に無い、測った CSIDL の番号。
pub(super) const UNKNOWN_NUMBERS: [u32; 2] = [0x3F, 0x7F];
/// 道筋の無いフォルダー (CSIDL_DRIVES)。
pub(super) const DRIVES: u32 = 0x11;
/// 道筋の無いフォルダーの答え (E_FAIL)。
const E_FAIL: u32 = 0x8000_4005;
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
    /// Windows の 32 ビットのシステムのフォルダー。
    SystemX86,
    /// フォント。
    Fonts,
    /// 利用者のスタート メニュー。
    StartMenu,
    /// 利用者のスタート メニューのプログラム。
    Programs,
    /// 利用者のデスクトップ。
    Desktop,
    /// 全員のスタート メニュー。
    CommonStartMenu,
    /// 全員のスタート メニューのプログラム。
    CommonPrograms,
    /// 全員のスタートアップ。
    CommonStartup,
    /// 全員のデスクトップ。
    CommonDesktop,
    /// 全員のひな形。
    CommonTemplates,
    /// 全員の文書。
    CommonDocuments,
    /// アプリを入れる所 (このプロセスのビット数)。
    ProgramFiles,
    /// 32 ビットのアプリを入れる所。
    ProgramFilesX86,
    /// アプリが分け合うファイルの所 (このプロセスのビット数)。
    CommonFiles,
    /// 32 ビットのアプリが分け合うファイルの所。
    CommonFilesX86,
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
    pub(super) const fn of_csidl(csidl: u32) -> Option<Folder> {
        match csidl {
            0x02 => Some(Folder::Programs),
            0x05 => Some(Folder::Documents),
            0x0B => Some(Folder::StartMenu),
            0x10 => Some(Folder::Desktop),
            0x14 => Some(Folder::Fonts),
            0x16 => Some(Folder::CommonStartMenu),
            0x17 => Some(Folder::CommonPrograms),
            0x18 => Some(Folder::CommonStartup),
            0x19 => Some(Folder::CommonDesktop),
            0x1A => Some(Folder::Roaming),
            0x1C => Some(Folder::Local),
            0x23 => Some(Folder::ProgramData),
            0x24 => Some(Folder::Windows),
            0x25 => Some(Folder::System),
            0x26 => Some(Folder::ProgramFiles),
            0x28 => Some(Folder::Profile),
            0x29 => Some(Folder::SystemX86),
            0x2A => Some(Folder::ProgramFilesX86),
            0x2B => Some(Folder::CommonFiles),
            0x2C => Some(Folder::CommonFilesX86),
            0x2D => Some(Folder::CommonTemplates),
            0x2E => Some(Folder::CommonDocuments),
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
            Folder::SystemX86 => &["Windows", "SysWOW64"],
            Folder::Fonts => &["Windows", "Fonts"],
            Folder::StartMenu => &["Users", "sake", "AppData", "Roaming", "Microsoft", "Windows", "Start Menu"],
            Folder::Programs => &["Users", "sake", "AppData", "Roaming", "Microsoft", "Windows", "Start Menu", "Programs"],
            Folder::Desktop => &["Users", "sake", "Desktop"],
            Folder::CommonStartMenu => &["ProgramData", "Microsoft", "Windows", "Start Menu"],
            Folder::CommonPrograms => &["ProgramData", "Microsoft", "Windows", "Start Menu", "Programs"],
            Folder::CommonStartup => &["ProgramData", "Microsoft", "Windows", "Start Menu", "Programs", "Startup"],
            Folder::CommonDesktop => &["Users", "Public", "Desktop"],
            Folder::CommonTemplates => &["ProgramData", "Microsoft", "Windows", "Templates"],
            Folder::CommonDocuments => &["Users", "Public", "Documents"],
            Folder::ProgramFiles | Folder::ProgramFilesX86 => &["Program Files (x86)"],
            Folder::CommonFiles | Folder::CommonFilesX86 => &["Program Files (x86)", "Common Files"],
        }
    }

    /// ITEMIDLIST の項目の名前にする、根からの部分。システムのフォルダーは名前空間では `System32` (guest/shpaths.golden の
    /// loc.path)。
    ///
    /// # 契約
    /// - 後: [`Folder::parts`] か、システムのフォルダーの名前空間の名前 @test(sake::guests shpaths::the_default_host_matches_windows)
    #[must_use]
    pub(super) const fn listed(self) -> &'static [&'static str] {
        match self {
            Folder::System => &["Windows", "System32"],
            Folder::Documents | Folder::Roaming | Folder::Local | Folder::LocalLow | Folder::Profile | Folder::ProgramData | Folder::Windows
            | Folder::SystemX86 | Folder::Fonts | Folder::StartMenu | Folder::Programs | Folder::Desktop | Folder::CommonStartMenu
            | Folder::CommonPrograms | Folder::CommonStartup | Folder::CommonDesktop | Folder::CommonTemplates | Folder::CommonDocuments
            | Folder::ProgramFiles | Folder::ProgramFilesX86 | Folder::CommonFiles | Folder::CommonFilesX86 => self.parts(),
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

    /// 自分の組: 初めて尋ねたかを一緒に決めるフォルダーの印。
    ///
    /// # 契約
    /// - 後: 利用者のフォルダーと、全員のスタート メニューから文書までは [`PERSONAL`]。他はフォルダーごとの、一つの印 @kani(shell32_folder_errors) @test(sake::guests oncepairs::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 組の印は型ごとに決まる値 (証明は shell32_folder_errors)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u16)]
    const fn group(self) -> u16 {
        match self {
            Folder::ProgramData => 1,
            Folder::Windows => 1 << 1,
            Folder::System => 1 << 2,
            Folder::Profile => PROFILE,
            Folder::Documents | Folder::Roaming | Folder::Local | Folder::StartMenu | Folder::Programs | Folder::Desktop
            | Folder::CommonStartMenu | Folder::CommonPrograms | Folder::CommonStartup | Folder::CommonDesktop | Folder::CommonTemplates | Folder::CommonDocuments => PERSONAL,
            Folder::LocalLow => 1 << 5,
            Folder::SystemX86 => 1 << 6,
            Folder::Fonts => 1 << 7,
            Folder::ProgramFiles => 1 << 8,
            Folder::ProgramFilesX86 => 1 << 9,
            Folder::CommonFiles => 1 << 10,
            Folder::CommonFilesX86 => 1 << 11,
        }
    }

    /// 作る指定が、自分の組の他に覚えさせる組: 道筋の始まりのフォルダーのもの。
    ///
    /// # 契約
    /// - 後: 利用者のフォルダーは [`Folder::Profile`]、全員のスタート メニューとひな形は [`Folder::ProgramData`]、フォントは [`Folder::Windows`] の組。他は無い (0) @kani(shell32_folder_errors) @test(sake::guests oncemarks::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 組の印は型ごとに決まる値 (証明は shell32_folder_errors)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u16)]
    const fn base(self) -> u16 {
        match self {
            Folder::Documents | Folder::Roaming | Folder::Local | Folder::LocalLow | Folder::StartMenu | Folder::Programs | Folder::Desktop => PROFILE,
            Folder::CommonStartMenu | Folder::CommonPrograms | Folder::CommonStartup | Folder::CommonTemplates => Folder::ProgramData.group(),
            Folder::Fonts => Folder::Windows.group(),
            Folder::ProgramData | Folder::Windows | Folder::System | Folder::Profile | Folder::SystemX86 | Folder::CommonDesktop | Folder::CommonDocuments
            | Folder::ProgramFiles | Folder::ProgramFilesX86 | Folder::CommonFiles | Folder::CommonFilesX86 => 0,
        }
    }
}

/// 利用者のフォルダーの組。
const PROFILE: u16 = 1 << 3;
/// 文書などの、利用者と全員の置き換えられるフォルダーの組。
const PERSONAL: u16 = 1 << 4;
/// 全ての組。
const EVERY: u16 = 0x0FFF;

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

/// 道筋を尋ねないのに、フォルダーの組を覚えさせる動作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Shown {
    /// アイコンの在る所か、アイコンか、無い道筋の用意。
    Icon,
    /// 空の名前のアイコンの在る所。
    EmptyName,
    /// 見える名前を持つフォルダー (Program Files とスタート メニュー) のアイコンの在る所。
    Localized,
}

/// プロセスがこれまでに尋ねたフォルダーの組 ([`Folder::group`])。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
#[save(transparent)]
pub(crate) struct Lookups(u16);

impl Lookups {
    /// VerQueryValueA・W が、名前を版の情報の子の名前と比べた (guest/krkrpaths.golden。比べる子が無ければ変わらない、
    /// guest/oncefolderq.golden)。
    ///
    /// # 契約
    /// - 後: 文書と利用者のデータの組を尋ねたことになる @test(sake::guests krkrpaths::the_default_host_matches_windows)
    /// - 変える: self
    #[flux_rs::spec(fn(&mut Lookups))]
    pub(crate) const fn names_compared(&mut self) {
        self.0 |= PERSONAL;
    }

    /// 動作 `shown` をした。
    ///
    /// # 契約
    /// - 後: 文書などの組、空の名前なら利用者のフォルダーの組も、見える名前を持つフォルダーなら全ての組を尋ねたことになる @kani(shell32_folder_errors) @test(sake::guests oncemarks::the_default_host_matches_windows)
    /// - 変える: self
    #[flux_rs::spec(fn(&mut Lookups, Shown))]
    pub(super) const fn shown(&mut self, shown: Shown) {
        self.0 |= match shown {
            Shown::Icon => PERSONAL,
            Shown::EmptyName => PERSONAL | PROFILE,
            Shown::Localized => EVERY,
        };
    }

    /// フォルダー `folder` を `asked` で尋ねて、成功した後の最後のエラー。
    ///
    /// # 契約
    /// - 後: 作る指定なら ERROR_ALREADY_EXISTS、既定の道筋は 0。他は、フォルダーの組の初めの問い合わせなら 0、以後は ERROR_NO_TOKEN。尋ねた組 (LocalLow は文書の組も、作る指定なら [`Folder::base`] も) を覚える。既定の道筋で覚えるのは文書の組だけ @kani(shell32_folder_errors) @test(sake::guests folderw::the_default_host_matches_windows) @test(sake::guests oncefolderd::the_default_host_matches_windows) @test(sake::guests oncepairs::the_default_host_matches_windows) @test(sake::guests oncemarks::the_default_host_matches_windows)
    /// - 変える: self
    #[flux_rs::spec(fn(&mut Lookups, Folder, Asked) -> WinError)]
    pub(super) const fn after(&mut self, folder: Folder, asked: Asked) -> WinError {
        let first = self.0 & folder.group() == 0;
        let own = folder.group() | if matches!(folder, Folder::LocalLow) { PERSONAL } else { 0 };
        self.0 |= match asked {
            Asked::Current => own,
            Asked::Create => own | folder.base(),
            Asked::Default => own & PERSONAL,
        };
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

/// `SHGetFolderPath(持ち主, CSIDL と旗, トークン, 道筋の種類, 入れ物)` の A か W。`bytes` はフォルダーの道筋の、終わりの 0 を付けた
/// 入れ物の中身。
///
/// # 契約
/// - 拒む: 測っていない番号、CSIDL_FLAG_CREATE の他の旗、2 を超える道筋の種類、NULL でないトークン、書けない入れ物は `End`
/// - 後: 道筋と終わりの 0 を入れ物に書いて S_OK。CSIDL_DRIVES は E_FAIL と最後のエラー 0、知らない番号は E_INVALIDARG で、どちらも入れ物に触れない (知らない番号は最後のエラーにも) @test(sake::guests folderw::the_default_host_matches_windows) @test(sake::guests shdir::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 道筋を書いた後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
fn folder_path(ctx: &mut Ctx<'_, '_, Shell32>, api: &'static str, (_owner, csidl, token, kind, path): FolderPathArgs, bytes: fn(Folder) -> Vec<u8>) -> Result<Reply, End> {
    if token.0 != 0 {
        return Err(unsupported(api, Shell32Case::FolderToken));
    }
    let (number, flags) = split_csidl(csidl.0);
    if flags & !CREATE != 0 || kind.0 > TYPE_MOST {
        return Err(unsupported(api, Shell32Case::FolderFlags));
    }
    let Some(folder) = Folder::of_csidl(number) else {
        return match csidl.0 {
            DRIVES if kind.0 == 0 => ctx.fail(WinError::SUCCESS, E_FAIL),
            _ if UNKNOWN_NUMBERS.contains(&number) => Ok(Reply::Return(E_INVALIDARG)),
            _ => Err(unsupported(api, Shell32Case::UnmeasuredFolder)),
        };
    };
    abi::write_bytes(ctx.process(), ctx.env(), path, &bytes(folder)).or_unsupported(api, Shell32Case::UnwritableBuffer)?;
    let asked = if flags == CREATE { Asked::Create } else if kind.0 == TYPE_DEFAULT { Asked::Default } else { Asked::Current };
    found(ctx, folder, asked)?;
    Ok(Reply::Return(S_OK))
}

/// `SHGetFolderPath` の引数。
type FolderPathArgs = (Hwnd, Csidl, KernelHandle, Flags, Va);

#[flux_rs::spec(fn(&mut Ctx<Shell32>, (Hwnd, Csidl, KernelHandle, Flags, Va)) -> Result<Reply, End>)]
fn sh_get_folder_path_w(ctx: &mut Ctx<'_, '_, Shell32>, args: FolderPathArgs) -> Result<Reply, End> {
    folder_path(ctx, "SHGetFolderPathW", args, wide)
}

#[flux_rs::spec(fn(&mut Ctx<Shell32>, (Hwnd, Csidl, KernelHandle, Flags, Va)) -> Result<Reply, End>)]
fn sh_get_folder_path_a(ctx: &mut Ctx<'_, '_, Shell32>, args: FolderPathArgs) -> Result<Reply, End> {
    folder_path(ctx, "SHGetFolderPathA", args, |folder| folder.path().bytes().chain([0]).collect())
}

#[cfg(kani)]
mod proofs;
