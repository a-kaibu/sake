//! モジュールのハンドル (kernel32 の `GetModuleHandleA`・`GetModuleHandleW`)。
//!
//! 名前は大文字と小文字を区別せずに、読み込んだモジュール (実行ファイルと、ゲストの中で動く DLL) の
//! ファイルの名前と比べる。拡張子の無い名前には ".dll" を足し、終わりの "." は拡張子が無い印として
//! 外す。見つからなければ NULL と ERROR_MOD_NOT_FOUND。互換層が関数の表で作る DLL (kernel32 など) は
//! ゲストのメモリに像が無いので、その名前は扱わない (guest/modules.golden)。

use super::api::{Api, At, api, unsupported};
use super::error::WinError;
use super::modules::file_name;
use super::{Env, Reply, Windows, access_violation};
use crate::end::End;
use crate::guest::Va;

/// モジュールのハンドルの関数。
pub static APIS: [Api; 2] = [
    api!("kernel32", "GetModuleHandleA", get_module_handle_a, 1),
    api!("kernel32", "GetModuleHandleW", get_module_handle_w, 1),
];

/// 名前の長さの上限 (MAX_PATH、0 を含まない)。
const MAX_NAME: usize = 260;

/// 名前を、比べるファイルの名前 (小文字) にする。
///
/// # 契約
/// - 前: なし
/// - 後: 終わりが "." ならそれを外した小文字の名前 (拡張子を足さない)、そうでなければ [`file_name`] の名前 @test(sake::modules modules::the_default_host_matches_windows)
pub(super) fn compared(name: &str) -> String {
    match name.strip_suffix('.') {
        Some(bare) => bare.to_ascii_lowercase(),
        None => file_name(name),
    }
}

impl Windows {
    /// 名前のモジュールの基底。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: パスを含む名前と、一度も読み込んでいない互換層が作る DLL の名前は `Unsupported`
    /// - 後: 実行ファイルのファイルの名前なら実行ファイルの基底、読み込んだ DLL ならその基底、読み込んだ表の DLL ならそのハンドル、どれでもなければ `None` @test(sake::modules modules::the_default_host_matches_windows)
    /// - 変える: self, env
    /// - 失敗: 変えうる env — 表の DLL のページを置く途中で止まる
    fn module_named(&mut self, env: &mut Env<'_>, api: &'static str, name: &str) -> Result<Option<u32>, End> {
        if name.contains(['\\', '/']) {
            return Err(unsupported(api, "パスを含む名前"));
        }
        let wanted = compared(name);
        if let Some(loaded) = self.modules.iter().find(|loaded| loaded.name == wanted) {
            return Ok(Some(loaded.base));
        }
        if self.exe_file_name().eq_ignore_ascii_case(&wanted) {
            return Ok(Some(self.image_base));
        }
        let stem = module_stem(&wanted).to_owned();
        if !self.beside_exe(&wanted) && (served(&stem) || self.table_modules.contains_key(&stem)) {
            // 読み込んだ後に全て放した表の DLL は、読み込んでいない。
            if self.table_modules.contains_key(&stem) {
                return self.table_handle(env, &stem);
            }
            return Err(unsupported(api, "互換層が作る DLL (kernel32 など) の、読み込んでいない名前"));
        }
        if !self.beside_exe(&wanted) && self.known_dll(&wanted) {
            return Err(unsupported(api, "互換層が作る DLL (kernel32 など) の名前"));
        }
        Ok(None)
    }

    /// 見つけた基底を返すか、NULL と ERROR_MOD_NOT_FOUND で失敗する。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 最後のエラーを書けなければ失敗
    /// - 後: 見つかれば基底 (最後のエラーは変えない)、無ければ NULL と ERROR_MOD_NOT_FOUND @test(sake::modules modules::the_default_host_matches_windows)
    /// - 変える: env
    /// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
    fn module_reply(&self, env: &mut Env<'_>, at: At, found: Option<u32>) -> Result<Reply, End> {
        match found {
            Some(base) => Ok(Reply::Return(base)),
            None => self.fail(env, at.thread, WinError::MOD_NOT_FOUND, 0),
        }
    }
}

/// 互換層の関数の表に、名前 `module` の DLL の関数があるか。
///
/// # 契約
/// - 前: なし
/// - 後: どれかの表に `module` の関数があれば true @test(sake::modules modules::the_default_host_matches_windows)
pub(super) fn served(module: &str) -> bool {
    super::api::TABLES.iter().flat_map(|apis| apis.iter()).any(|spec| spec.module == module)
}

/// ".dll" を外した名前 (互換層の関数の表の DLL の名前)。
///
/// # 契約
/// - 前: なし
/// - 後: 終わりの ".dll" を外した名前。無ければそのまま @test(sake::modules modules::the_default_host_matches_windows)
pub(super) fn module_stem(name: &str) -> &str {
    name.strip_suffix(".dll").unwrap_or(name)
}

/// NULL は実行ファイルの基底、名前はそのモジュールの基底。
///
/// # 契約
/// - 前: なし
/// - 拒む: 名前が読めなければ例外。260 バイトを超える名前、パスを含む名前、互換層が作る DLL の名前は `Unsupported`
/// - 後: 見つかれば基底、無ければ NULL と ERROR_MOD_NOT_FOUND @test(sake::window window::the_default_host_matches_windows) @test(sake::modules modules::the_default_host_matches_windows) @test(sake::dynamic dynamic::the_default_host_matches_windows)
/// - 変える: win, env
/// - 失敗: 変えうる win, env — 表の DLL のページを置くか最後のエラーを書く途中で止まる
fn get_module_handle_a(win: &mut Windows, env: &mut Env<'_>, at: At, [name]: [u32; 1]) -> Result<Reply, End> {
    const API: &str = "GetModuleHandleA";
    if name == 0 {
        return Ok(Reply::Return(win.image_base));
    }
    let text = match env.mem(win.process, |mem| mem.read_c_string(Va::new(name), MAX_NAME.saturating_add(1)))? {
        Ok(Some(text)) => text,
        Ok(None) => return Err(unsupported(API, "260 バイトを超える名前")),
        Err(fault) => return Ok(Reply::Raise(access_violation(at.eip, fault))),
    };
    let Ok(text) = String::from_utf8(text) else {
        return Err(unsupported(API, "ASCII でない名前"));
    };
    if !text.is_ascii() {
        return Err(unsupported(API, "ASCII でない名前"));
    }
    let found = win.module_named(env, API, &text)?;
    win.module_reply(env, at, found)
}

/// `GetModuleHandleA` と同じく、名前を UTF-16 で受ける。
///
/// # 契約
/// - 前: なし
/// - 拒む: 名前が読めなければ例外。260 文字を超える名前、ASCII でない名前、パスを含む名前、互換層が作る DLL の名前は `Unsupported`
/// - 後: 見つかれば基底、無ければ NULL と ERROR_MOD_NOT_FOUND @test(sake::modules modules::the_default_host_matches_windows)
/// - 変える: win, env
/// - 失敗: 変えうる win, env — 表の DLL のページを置くか最後のエラーを書く途中で止まる
fn get_module_handle_w(win: &mut Windows, env: &mut Env<'_>, at: At, [name]: [u32; 1]) -> Result<Reply, End> {
    const API: &str = "GetModuleHandleW";
    if name == 0 {
        return Ok(Reply::Return(win.image_base));
    }
    let mut text = String::new();
    let mut addr = Va::new(name);
    loop {
        if text.len() > MAX_NAME {
            return Err(unsupported(API, "260 文字を超える名前"));
        }
        let mut unit = [0u8; 2];
        if let Err(fault) = env.mem(win.process, |mem| mem.read(addr, &mut unit))? {
            return Ok(Reply::Raise(access_violation(at.eip, fault)));
        }
        let unit = u16::from_le_bytes(unit);
        if unit == 0 {
            break;
        }
        match u8::try_from(unit).ok().filter(u8::is_ascii) {
            Some(byte) => text.push(char::from(byte)),
            None => return Err(unsupported(API, "ASCII でない名前")),
        }
        addr = addr.wrapping_add(2);
    }
    let found = win.module_named(env, API, &text)?;
    win.module_reply(env, at, found)
}
