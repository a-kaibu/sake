//! 実行ファイルと DLL の資源のカーソル (LoadCursorA(モジュール, 名前))。
//!
//! Windows 実機 (guest/rescursor.golden、資源は guest/rescursor.rc) で測った規則:
//! - RT_GROUP_CURSOR の名前 (大文字と小文字を区別しない) か番号で引き、在れば最後のエラーを 0 にしてカーソルを返す。
//!   同じモジュールの同じ名前には何度でも同じハンドル (共有のカーソル)、同じ像を指す別の名前には別のハンドル。
//! - 共有のカーソルの DestroyCursor は今のカーソルでも TRUE を返し、消えない (後の LoadCursorA も同じハンドル)。
//! - 無い名前と番号 (RT_CURSOR の像の番号やシステムのカーソルの番号も) は NULL と ERROR_RESOURCE_TYPE_NOT_FOUND。
//!   アイコンの組の無いモジュールの LoadIconA も同じ。
//! - LoadIconA も (guest/resicon.golden、資源は guest/resicon.rc) RT_GROUP_ICON の名前か番号で引き、在れば最後のエラーを 0 に
//!   して (モジュール, 名前) ごとの共有のハンドルを返す。無い名前と像の番号は NULL と ERROR_RESOURCE_TYPE_NOT_FOUND、
//!   アイコンの組の名前の LoadCursorA も同じ。DestroyIcon は TRUE を返して最後のエラーを変えず、消えない。
//!
//! 測った像は 32x32 の白黒 (BITMAPINFOHEADER、XOR と AND の面) の一つだけの組。カーソルの形は CreateCursor と同じ形
//! (上から下への行、2 バイトの境) で覚える。

use super::cursor::{Cursor, Hcursor};
use crate::end::End;
use crate::guest::Va;
use crate::pe::{Data, Key};
use crate::win::api::{At, unsupported};
use crate::win::error::WinError;
use crate::win::{Env, Reply, Windows};

/// RT_CURSOR。
const RT_CURSOR: u16 = 1;
/// RT_GROUP_CURSOR。
const RT_GROUP_CURSOR: u16 = 12;
/// RT_GROUP_ICON。
const RT_GROUP_ICON: u16 = 14;
/// 測った像の幅と高さ。
const MEASURED_SIDE: u32 = 32;
/// 測った組の見出しの大きさ (reserved・type・count) と、一つの項目の大きさ。
const GROUP_HEADER: usize = 6;
const GROUP_ENTRY: usize = 14;
/// 像の熱点の後の BITMAPINFOHEADER の大きさ。
const INFO_LEN: usize = 40;
/// 白黒の色の表の大きさ。
const PALETTE_LEN: usize = 8;
/// 読む像の最も大きいバイト数 (測った像の 2 倍)。
const IMAGE_LIMIT: u32 = 0x400;

/// 名前の引数の読み方。
enum Name {
    /// 資源の名前か番号。
    Key(Key),
    /// 名前を読めなかったときの access violation の答え。
    Raise(Reply),
}

/// "#" で始まる資源の名前の読み方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Hash {
    /// "#" に続く十進の数を番号として読む (FindResourceA、guest/findres.golden の find.hash_type・find.hash_name)。
    Number,
    /// 測っていないので断る。
    Refuse,
}

/// # 契約
/// - 前: なし
/// - 拒む: ASCII でない名前、256 バイトを超える名前、`Hash::Refuse` で "#" で始まる名前、`Hash::Number` で "#" に 16 ビットに収まる十進の数が続かない名前なら `End`
/// - 後: HIWORD が 0 なら番号、`Hash::Number` で "#" と十進の数ならその番号、他は大文字にした UTF-16 の名前。読めなければ access violation の答え @test(the_rescursor_scenario_translated_matches_windows) @test(sake::findres findres::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 名前を読む途中で止まる
fn read_name(win: &Windows, env: &mut Env<'_>, at: At, api: &'static str, name: u32, hash: Hash) -> Result<Name, End> {
    let text = match super::api::name(win, env, at, api, name)? {
        Ok(Ok(text)) => text,
        Ok(Err(id)) => return Ok(Name::Key(Key::Id(id))),
        Err(reply) => return Ok(Name::Raise(reply)),
    };
    // 実機は ASCII 以外のバイトの名前も引いて、普通は無いので graceful に失敗させる
    // (membad プローブの frn.highbytes は 0)。バイトをそのまま UTF-16 の単位に広げる — 資源の名前と
    // 一致することはないので、正確な字の写像は動作に出ない。
    if let Some(digits) = text.strip_prefix(b"#") {
        let hashed = match hash {
            Hash::Number => hashed_id(digits).map(Some).ok_or(unsupported(api, "# の後が 16 ビットの十進の数でない資源の名前")),
            // 実機は他の API では # で始まる名前を字義通りの名前として引く — 普通は無くて graceful に失敗する
            // (membad プローブの cursor.hash_arrow/hash_bad は両方 0)。下の字義の名前の道へ進む。
            Hash::Refuse => Ok(None),
        }?;
        if let Some(id) = hashed {
            return Ok(Name::Key(Key::Id(id)));
        }
    }
    Ok(Name::Key(Key::Name(text.to_ascii_uppercase().iter().map(|byte| u16::from(*byte)).collect())))
}

/// [`read_name`] の名前か、読めなかったときの access violation の答え。
///
/// # 契約
/// - 前: なし
/// - 拒む: [`read_name`] の拒むものなら `End`
/// - 後: 名前か番号の鍵、読めなければ access violation の答え @test(the_rescursor_scenario_translated_matches_windows) @test(sake::findres findres::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 名前を読む途中で止まる
pub(crate) fn key_of(win: &Windows, env: &mut Env<'_>, at: At, api: &'static str, name: u32, hash: Hash) -> Result<Result<Key, Reply>, End> {
    Ok(match read_name(win, env, at, api, name, hash)? {
        Name::Key(key) => Ok(key),
        Name::Raise(reply) => Err(reply),
    })
}

/// "#" の後の十進の数字の番号。
///
/// # 契約
/// - 前: なし
/// - 拒む: 空、十進の数字でない文字、16 ビットを超える数なら `None`
/// - 後: 十進の数の番号 @test(sake::findres findres::the_default_host_matches_windows)
fn hashed_id(digits: &[u8]) -> Option<u16> {
    if digits.is_empty() {
        return None;
    }
    let mut value: u16 = 0;
    for &digit in digits {
        if !digit.is_ascii_digit() {
            return None;
        }
        value = value.checked_mul(10)?.checked_add(u16::from(digit.wrapping_sub(b'0')))?;
    }
    Some(value)
}

/// モジュール `module` の資源の、言語が一つの在りか。
///
/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: 選ばれた言語の在りか、無ければ `None` @test(the_rescursor_scenario_translated_matches_windows)
pub(super) fn single(win: &Windows, _api: &'static str, module: u32, kind: u16, name: &Key) -> Result<Option<Data>, End> {
    // 実機は資源のディレクトリの無いモジュールでも graceful に「無い」とする (membad プローブの nores.self)。
    let Some(Some(resources)) = win.resources_of(module) else {
        return Ok(None);
    };
    Ok(one_language(resources.languages(&Key::Id(kind), name), crate::win::nls::default_locale(win)))
}

/// 言語ごとの在りかのうち、実機の規則で選ばれる一つのもの。
///
/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: 一つならそれ。複数なら中立・利用者の地域の第一言語・英語・最初の優先順。空なら `None` @test(the_rescursor_scenario_translated_matches_windows)
pub(crate) fn one_language(languages: &[Data], locale: u32) -> Option<Data> {
    match languages {
        [] => None,
        // 一つだけなら言語が合わなくてもそれを読む (loadstr.golden の german.only)。
        [data] => Some(*data),
        // 実機測定: 複数なら中立 (言語 0) が最優先 (loadstr.golden の both.which は中立)、
        // 中立が無ければ利用者の地域の第一言語 (日本語のマシンでは jp+de の塊から日本語)、
        // それも無ければ英語 (loadstr.golden の ls320.deen は en)。利用者の地域であって
        // スレッドの地域ではない (SetThreadLocale を 0x409 にしても日本語が選ばれた)。
        // 資源の解決は塊の単位で、選んだ言語の塊に番号が無ければ見つからない (two.nonneutral)。
        multiple => {
            let primary = |langid: u32| langid & 0x3ff;
            multiple
                .iter()
                .find(|data| data.language == 0)
                .or_else(|| multiple.iter().find(|data| primary(u32::from(data.language)) == primary(locale) && primary(locale) != 0))
                .or_else(|| multiple.iter().find(|data| primary(u32::from(data.language)) == primary(0x409)))
                .or_else(|| multiple.first())
                .copied()
        }
    }
}

/// 資源を引く関数のモジュール (NULL なら実行ファイル) と名前の引数を読む。
///
/// # 契約
/// - 前: なし
/// - 拒む: [`read_name`] の拒むものなら `End`
/// - 後: (モジュール、名前) か、名前を読めなかったときの access violation の答え @test(sake::accel accel::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 名前を読む途中で止まる
pub(super) fn resource_key(win: &Windows, env: &mut Env<'_>, at: At, api: &'static str, [module, name]: [u32; 2]) -> Result<Result<(u32, Key), Reply>, End> {
    let module = if module == 0 { win.image_base } else { module };
    Ok(key_of(win, env, at, api, name, Hash::Refuse)?.map(|key| (module, key)))
}

/// 表の資源 (アクセラレータの表・メニュー) の読む最も大きいバイト数。
const TABLE_LIMIT: u32 = 0x1_0000;

/// モジュール `module` の種類 `kind`・名前 `name` の表の資源 (言語が一つ) の内容のバイト。
///
/// # 契約
/// - 前: なし
/// - 拒む: [`single`] の拒むもの、[`TABLE_LIMIT`] を超えるか読めない内容なら `End`
/// - 後: 在れば内容のバイト、無ければ `None` @test(sake::accel accel::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 読む途中で止まる
pub(super) fn table_bytes(win: &Windows, env: &mut Env<'_>, api: &'static str, module: u32, kind: u16, name: &Key) -> Result<Option<Vec<u8>>, End> {
    let Some(data) = single(win, api, module, kind, name)? else {
        return Ok(None);
    };
    if data.size > TABLE_LIMIT {
        return Err(unsupported(api, "大きすぎる表の資源"));
    }
    let mut bytes = vec![0u8; crate::guest::host_len(data.size)];
    if env.mem(win.process, |mem| mem.read(Va::new(module.wrapping_add(data.rva)), &mut bytes))?.is_err() {
        return Err(unsupported(api, "読めない表の資源"));
    }
    Ok(Some(bytes))
}

/// モジュールの資源の内容のバイト。
///
/// # 契約
/// - 前: なし
/// - 拒む: [`IMAGE_LIMIT`] を超えるか読めない内容なら `End`
/// - 後: 内容のバイト @test(the_rescursor_scenario_translated_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 読む途中で止まる
fn bytes_of(win: &Windows, env: &mut Env<'_>, module: u32, data: Data) -> Result<Vec<u8>, End> {
    const API: &str = "LoadCursorA";
    if data.size > IMAGE_LIMIT {
        return Err(unsupported(API, "大きすぎる資源のカーソル"));
    }
    let mut bytes = vec![0u8; crate::guest::host_len(data.size)];
    if env.mem(win.process, |mem| mem.read(Va::new(module.wrapping_add(data.rva)), &mut bytes))?.is_err() {
        return Err(unsupported(API, "読めない資源のカーソル"));
    }
    Ok(bytes)
}

/// # 契約
/// - 前: なし
/// - 後: `bytes` の `at` からの little endian の 16 ビット (外なら 0)
fn word(bytes: &[u8], at: usize) -> u16 {
    bytes.get(at..at.saturating_add(2)).and_then(|pair| pair.try_into().ok()).map_or(0, u16::from_le_bytes)
}

/// # 契約
/// - 前: なし
/// - 後: `bytes` の `at` からの little endian の 32 ビット (外なら 0)
fn dword(bytes: &[u8], at: usize) -> u32 {
    bytes.get(at..at.saturating_add(4)).and_then(|quad| quad.try_into().ok()).map_or(0, u32::from_le_bytes)
}

/// RT_GROUP_CURSOR の内容から、一つだけの像の RT_CURSOR の番号。
///
/// # 契約
/// - 前: なし
/// - 拒む: カーソルの組でない見出し、一つでない像の数なら `End`
/// - 後: 項目に書いた大きさに関わらず、像の番号 @test(the_rescursor_scenario_translated_matches_windows)
fn image_id(group: &[u8]) -> Result<u16, End> {
    const API: &str = "LoadCursorA";
    if group.len() < GROUP_HEADER.saturating_add(GROUP_ENTRY) || word(group, 0) != 0 || word(group, 2) != 2 {
        return Err(unsupported(API, "壊れたカーソルの組"));
    }
    if word(group, 4) != 1 {
        return Err(unsupported(API, "一つでない像のカーソルの組"));
    }
    // 一つだけの項目は、書いた大きさ・面・色に関わらずその像を使う (guest/rescursor.golden の krkr.form・wide.form)。
    Ok(word(group, GROUP_HEADER.saturating_add(12)))
}

/// RT_CURSOR の内容 (熱点と白黒の DIB) からカーソルの形を作る。
///
/// # 契約
/// - 前: なし
/// - 拒む: 32x32 の白黒の圧縮の無い DIB でなければ `End`
/// - 後: 熱点、大きさ、上から下への行の AND と XOR の面 @test(the_rescursor_scenario_translated_matches_windows)
fn shape(image: &[u8]) -> Result<Cursor, End> {
    const API: &str = "LoadCursorA";
    let info = 4usize;
    let fits = dword(image, info) == 40
        && dword(image, info.saturating_add(4)) == MEASURED_SIDE
        && dword(image, info.saturating_add(8)) == MEASURED_SIDE.saturating_mul(2)
        && word(image, info.saturating_add(12)) == 1
        && word(image, info.saturating_add(14)) == 1
        && dword(image, info.saturating_add(16)) == 0;
    if !fits {
        return Err(unsupported(API, "32x32 の白黒でない資源のカーソル"));
    }
    let row = 4usize;
    let rows = 32usize;
    let xor_start = info.saturating_add(INFO_LEN).saturating_add(PALETTE_LEN);
    let and_start = xor_start.saturating_add(row.saturating_mul(rows));
    let plane = |start: usize| -> Option<Vec<u8>> {
        let mut out = Vec::with_capacity(row.saturating_mul(rows));
        for line in (0..rows).rev() {
            let from = start.saturating_add(line.saturating_mul(row));
            out.extend_from_slice(image.get(from..from.saturating_add(row))?);
        }
        Some(out)
    };
    let (Some(and), Some(xor)) = (plane(and_start), plane(xor_start)) else {
        return Err(unsupported(API, "短い資源のカーソルの像"));
    };
    let hot = (i32::from(word(image, 0)), i32::from(word(image, 2)));
    Ok(Cursor { hot, size: (MEASURED_SIDE, MEASURED_SIDE), planes: [and, xor] })
}

/// LoadCursorA(モジュール, 名前) の資源のディレクトリのあるモジュール。
///
/// # 契約
/// - 前: なし
/// - 拒む: [`read_name`]・[`single`]・[`image_id`]・[`shape`] の拒むもの、像の無い組、ハンドルが尽きれば `End`
/// - 後: 在る組は最後のエラーを 0 にして (モジュール, 名前) ごとの共有のハンドルを返す。無い組は NULL と ERROR_RESOURCE_TYPE_NOT_FOUND @test(the_rescursor_scenario_translated_matches_windows)
/// - 変える: env, win.user
/// - 失敗: 変えうる env — 名前と内容を読むか最後のエラーを書く途中で止まる
pub(super) fn load(win: &mut Windows, env: &mut Env<'_>, at: At, module: u32, name: u32) -> Result<Reply, End> {
    const API: &str = "LoadCursorA";
    let key = match key_of(win, env, at, API, name, Hash::Refuse)? {
        Ok(key) => key,
        Err(reply) => return Ok(reply),
    };
    if let Some(handle) = win.user.cursors.loaded.get(&(module, key.clone())).copied() {
        return win.fail(env, at.thread, WinError::SUCCESS, handle.0);
    }
    let Some(group) = single(win, API, module, RT_GROUP_CURSOR, &key)? else {
        return win.fail(env, at.thread, WinError::RESOURCE_TYPE_NOT_FOUND, 0);
    };
    let id = image_id(&bytes_of(win, env, module, group)?)?;
    let Some(image) = single(win, API, module, RT_CURSOR, &Key::Id(id))? else {
        return Err(unsupported(API, "像の無いカーソルの組"));
    };
    let cursor = shape(&bytes_of(win, env, module, image)?)?;
    let handle = win.user.cursors.insert(cursor).ok_or(unsupported(API, "尽きたカーソルのハンドル"))?;
    win.user.cursors.loaded.insert((module, key), handle);
    win.fail(env, at.thread, WinError::SUCCESS, handle.0)
}

/// 共有の資源のアイコンか。
///
/// # 契約
/// - 前: なし
/// - 後: LoadIconA が資源のアイコンの組に振った共有のハンドルなら真 @test(the_resicon_scenario_translated_matches_windows)
#[must_use]
pub fn is_loaded_icon(win: &Windows, handle: Hcursor) -> bool {
    win.user.cursors.icons.values().any(|loaded| *loaded == handle)
}

/// 共有の資源のカーソルか。
///
/// # 契約
/// - 前: なし
/// - 後: LoadCursorA が資源から作った共有のハンドルなら真 @test(the_rescursor_scenario_translated_matches_windows)
#[must_use]
pub fn is_loaded(win: &Windows, handle: Hcursor) -> bool {
    win.user.cursors.loaded.values().any(|loaded| *loaded == handle)
}

/// LoadIconA(モジュール, 名前) の資源のディレクトリのあるモジュール。
///
/// # 契約
/// - 前: なし
/// - 拒む: [`read_name`]・[`single`] の拒むもの、ハンドルが尽きれば `End`
/// - 後: 在るアイコンの組は最後のエラーを 0 にして (モジュール, 名前) ごとの共有のハンドルを返す (番号と名前は別の組なら別のハンドル)。無い組 (像の番号も) とアイコンの組の無いモジュールは NULL と ERROR_RESOURCE_TYPE_NOT_FOUND @test(the_rescursor_scenario_translated_matches_windows) @test(the_resicon_scenario_translated_matches_windows)
/// - 変える: env, win.user
/// - 失敗: 変えうる env — 名前を読むか最後のエラーを書く途中で止まる
pub(super) fn load_icon(win: &mut Windows, env: &mut Env<'_>, at: At, module: u32, name: u32) -> Result<Reply, End> {
    const API: &str = "LoadIconA";
    let key = match key_of(win, env, at, API, name, Hash::Refuse)? {
        Ok(key) => key,
        Err(reply) => return Ok(reply),
    };
    if let Some(handle) = win.user.cursors.icons.get(&(module, key.clone())).copied() {
        return win.fail(env, at.thread, WinError::SUCCESS, handle.0);
    }
    if single(win, API, module, RT_GROUP_ICON, &key)?.is_none() {
        return win.fail(env, at.thread, WinError::RESOURCE_TYPE_NOT_FOUND, 0);
    }
    let handle = win.user.cursors.insert_icon(module, key).ok_or(unsupported(API, "尽きたアイコンのハンドル"))?;
    win.fail(env, at.thread, WinError::SUCCESS, handle.0)
}
