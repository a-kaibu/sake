//! キーボードの配列の関数 (GetKeyboardLayout・GetKeyboardLayoutNameA・LoadKeyboardLayoutA・
//! GetKeyboardState・MapVirtualKeyExA・ToAsciiEx・ToUnicode・GetKeyboardType)。
//!
//! 配列は米国の配列 (kbdus、HKL 0x04090409、名前 "00000409") の一つだけで、全てのスレッドが使う。
//! 文字は [`super::keys::us_char`]、走査コードは [`super::layout`] (guest/keyboard.golden)。

use super::keys::{Keys, us_char};
use super::layout::{Mapping, map};
use crate::end::End;
use crate::guest::Va;
use crate::host::Vk;
use crate::win::api::{Api, At, TRUE, api, unsupported};
use crate::win::error::WinError;
use crate::win::{Env, Reply, Windows};

/// キーボードの配列の関数。
pub static APIS: [Api; 8] = [
    api!("user32", "GetKeyboardLayout", get_keyboard_layout, 1),
    api!("user32", "GetKeyboardLayoutNameA", get_keyboard_layout_name_a, 1),
    api!("user32", "LoadKeyboardLayoutA", load_keyboard_layout_a, 2),
    api!("user32", "GetKeyboardState", get_keyboard_state, 1),
    api!("user32", "MapVirtualKeyExA", map_virtual_key_ex_a, 3),
    api!("user32", "ToAsciiEx", to_ascii_ex, 6),
    api!("user32", "ToUnicode", to_unicode, 6),
    api!("user32", "GetKeyboardType", get_keyboard_type, 1),
];

/// 米国の配列の HKL。
const HKL_US: u32 = 0x0409_0409;
/// 米国の配列の名前 (0 で終わる)。
const NAME_US: &[u8; 9] = b"00000409\0";
/// LoadKeyboardLayoutA の扱う印 (KLF_ACTIVATE・KLF_SUBSTITUTE_OK・KLF_NOTELLSHELL)。
const KLF_KNOWN: u32 = 0x0001 | 0x0002 | 0x0080;
/// 走査コードの、キーを離した印。
const KEY_UP: u32 = 0x8000;
/// ToUnicode の場所の長さの上限 (WCHAR の数)。
const UNICODE_LIMIT: u32 = 256;

/// # 契約
/// - 前: なし
/// - 拒む: 呼んだスレッドでないスレッドの番号は `Unsupported`
/// - 後: 0 か呼んだスレッドの番号なら米国の配列の HKL @test(sake::keyboard keyboard::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
fn get_keyboard_layout(win: &mut Windows, _: &mut Env<'_>, at: At, [thread]: [u32; 1]) -> Result<Reply, End> {
    let own = win.threads.get(&at.thread).is_some_and(|entry| entry.id == thread);
    if thread != 0 && !own {
        return Err(unsupported("GetKeyboardLayout", "呼んだスレッドでないスレッドの番号"));
    }
    Ok(Reply::Return(HKL_US))
}

/// # 契約
/// - 前: なし
/// - 拒む: 書けない場所は `Unsupported`
/// - 後: 米国の配列の名前 "00000409" を書いて TRUE @test(sake::keyboard keyboard::the_default_host_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env — 書く途中で止まる
fn get_keyboard_layout_name_a(win: &mut Windows, env: &mut Env<'_>, at: At, [out]: [u32; 1]) -> Result<Reply, End> {
    // 実機は場所を検証しない — NULL・読み取り専用のどれでも access violation (membad プローブの kbdname.*)。
    if let Err(reply) = crate::win::api::write_guest(win, env, at, out, NAME_US)? {
        return Ok(reply);
    }
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 前: なし
/// - 拒む: 米国の配列でない名前、KLF_ACTIVATE・KLF_SUBSTITUTE_OK・KLF_NOTELLSHELL 以外の印は `Unsupported`
/// - 後: 米国の配列の HKL。最後のエラーを 0 にする @test(sake::keyboard keyboard::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 名前を読むか最後のエラーを書く途中で止まる
fn load_keyboard_layout_a(win: &mut Windows, env: &mut Env<'_>, at: At, [name, flags]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "LoadKeyboardLayoutA";
    if flags & !KLF_KNOWN != 0 {
        return Err(unsupported(API, "KLF_ACTIVATE・KLF_SUBSTITUTE_OK・KLF_NOTELLSHELL 以外の印"));
    }
    // 実機は NULL の名前をエラーを変えずに 0 で返す (membad プローブの loadkbd.null)。
    if name == 0 {
        return Ok(Reply::Return(0));
    }
    // 実機は野性の名前を検証しない — access violation (membad プローブの loadkbd.wild)。
    let text = match env.mem(win.process, |mem| mem.read_c_string(Va::new(name), NAME_US.len()))? {
        Ok(text) => text,
        Err(fault) => return Ok(Reply::Raise(crate::win::access_violation(at.eip, fault))),
    };
    let us = NAME_US.strip_suffix(b"\0").unwrap_or(NAME_US);
    if text.as_deref() != Some(us) {
        return Err(unsupported(API, "米国の配列でない名前"));
    }
    // Windows 実機は最後のエラーを 0 にする。
    win.fail(env, at.thread, WinError::SUCCESS, HKL_US)
}

/// # 契約
/// - 前: なし
/// - 拒む: 書けない場所は `Unsupported`
/// - 後: 呼んだスレッドの同期のキーの状態 (待ち行列が無ければ [`QUEUELESS`]) の 256 バイトを書いて TRUE @test(sake::keyboard keyboard::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
fn get_keyboard_state(win: &mut Windows, env: &mut Env<'_>, at: At, [out]: [u32; 1]) -> Result<Reply, End> {
    let bytes = win.user.queues.get(&at.thread).map_or_else(queueless, |queue| queue.keys.bytes());
    // 実機は書けない出力先を (NULL・読み取り専用・縁のどれでも) ERROR_NOACCESS で FALSE とする (membad プローブの kbd.*)。
    if env.mem(win.process, |mem| mem.write(Va::new(out), &bytes))?.is_err() {
        return win.fail(env, at.thread, WinError::NOACCESS, 0);
    }
    Ok(Reply::Return(TRUE))
}

/// 待ち行列の無いスレッドの GetKeyboardState の切り替えの印 (Windows 実機: VK_RBUTTON と
/// 0xF0・0xF3・0xF6・0xFB の切り替えの印が立っている)。
const QUEUELESS: [u8; 5] = [0x02, 0xF0, 0xF3, 0xF6, 0xFB];

/// 待ち行列の無いスレッドのキーの状態。
///
/// # 契約
/// - 前: なし
/// - 後: [`QUEUELESS`] の仮想キーだけ切り替えの印 (1)、他は 0 の 256 バイト @test(sake::keyboard keyboard::the_default_host_matches_windows)
fn queueless() -> [u8; 256] {
    let mut bytes = [0; 256];
    for vk in QUEUELESS {
        if let Some(byte) = bytes.get_mut(usize::from(vk)) {
            *byte = 1;
        }
    }
    bytes
}

/// 配列のハンドルを確かめる。
///
/// # 契約
/// - 前: なし
/// - 拒む: 0 と米国の配列でない HKL は `Unsupported`
/// - 後: 米国の配列である
/// - 失敗: 何も変えない
fn us_layout(api: &'static str, hkl: u32) -> Result<(), End> {
    if hkl != 0 && hkl != HKL_US {
        return Err(unsupported(api, "米国の配列でない HKL"));
    }
    Ok(())
}

/// # 契約
/// - 前: なし
/// - 拒む: 0 から 3 でない種類、米国の配列でない HKL は `Unsupported`
/// - 後: 米国の配列の対応 (無ければ 0) @test(sake::keyboard keyboard::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn map_virtual_key_ex_a(win: &mut Windows, env: &mut Env<'_>, at: At, [code, kind, hkl]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "MapVirtualKeyExA";
    us_layout(API, hkl)?;
    // 実機は 4 (MAPVK_VK_TO_VSC_EX) を 0 と同じく読み、それより大きい種類は
    // ERROR_INVALID_PARAMETER で 0 を返す (membad プローブの mvk.kind4/kindwild)。
    if kind == 4 {
        return Ok(Reply::Return(map(code, Mapping::VkToScan)));
    }
    let Some(mapping) = Mapping::from_code(kind) else {
        return win.fail(env, at.thread, crate::win::WinError::INVALID_PARAMETER, 0);
    };
    Ok(Reply::Return(map(code, mapping)))
}

/// 渡されたキーの状態で仮想キーを文字にする。離したキーは文字にしない。
///
/// # 契約
/// - 前: なし
/// - 拒む: 読めない状態は `Unsupported`
/// - 後: 押したキーが米国の配列の文字になればその文字、離したキーか 256 以上の仮想キーか文字にならなければ `None`
/// - 変える: env
/// - 失敗: 変えうる env — 状態を読む途中で止まる
fn translate(win: &Windows, env: &mut Env<'_>, api: &'static str, vk: u32, scan: u32, state: u32) -> Result<Option<u8>, End> {
    // 実機は 256 以上の仮想キーを無音で翻訳しない (membad プローブの toascii.vk256/vk300/vkwild — 0 を返す)。
    // キーの状態の表は 256 バイトで、それ以上の番号のキーは物理的にありえない。
    let Ok(vk) = u8::try_from(vk) else { return Ok(None) };
    let mut bytes = [0u8; 256];
    env.mem(win.process, |mem| mem.read(Va::new(state), &mut bytes))?.map_err(|_| unsupported(api, "読めないキーの状態"))?;
    if scan & KEY_UP != 0 {
        return Ok(None);
    }
    Ok(us_char(Vk(vk), &Keys::from_bytes(bytes)))
}

/// 書く (書けなければ止める)。
///
/// # 契約
/// - 前: なし
/// - 拒む: 書けない場所は `Unsupported`
/// - 後: `out` に `bytes` を書く
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
fn put(win: &Windows, env: &mut Env<'_>, api: &'static str, out: u32, bytes: &[u8]) -> Result<(), End> {
    env.mem(win.process, |mem| mem.write(Va::new(out), bytes))?.map_err(|_| unsupported(api, "書けない場所"))
}

/// # 契約
/// - 前: なし
/// - 拒む: メニューの印、256 以上の仮想キー、読めない状態、書けない場所、米国の配列でない HKL は `Unsupported`
/// - 後: 押したキーが文字になれば WORD の下位のバイトだけに書いて 1、離したキーか文字にならなければ何も書かずに 0 @test(sake::keyboard keyboard::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 状態を読むか書く途中で止まる
fn to_ascii_ex(win: &mut Windows, env: &mut Env<'_>, _: At, [vk, scan, state, out, flags, hkl]: [u32; 6]) -> Result<Reply, End> {
    const API: &str = "ToAsciiEx";
    us_layout(API, hkl)?;
    if flags != 0 {
        return Err(unsupported(API, "メニューの印"));
    }
    let Some(char) = translate(win, env, API, vk, scan, state)? else { return Ok(Reply::Return(0)) };
    put(win, env, API, out, &[char])?;
    Ok(Reply::Return(1))
}

/// # 契約
/// - 前: なし
/// - 拒む: 印、長さが 0 か 256 を超える場所、256 以上の仮想キー、読めない状態、書けない場所は `Unsupported`
/// - 後: 場所の全てを 0 にし、押したキーが文字になれば UTF-16 の一文字を先頭に書いて 1、離したキーか文字にならなければ 0 @test(sake::keyboard keyboard::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 状態を読むか書く途中で止まる
fn to_unicode(win: &mut Windows, env: &mut Env<'_>, _: At, [vk, scan, state, out, len, flags]: [u32; 6]) -> Result<Reply, End> {
    const API: &str = "ToUnicode";
    if flags != 0 {
        return Err(unsupported(API, "印"));
    }
    if len == 0 || len > UNICODE_LIMIT {
        return Err(unsupported(API, "長さが 0 か 256 を超える場所"));
    }
    let char = translate(win, env, API, vk, scan, state)?;
    let units = usize::try_from(len).map_err(|_| crate::win::state("長さ"))?;
    let mut bytes = vec![0u8; units.saturating_mul(2)];
    if let (Some(char), Some(first)) = (char, bytes.first_mut()) {
        *first = char;
    }
    put(win, env, API, out, &bytes)?;
    Ok(Reply::Return(u32::from(char.is_some())))
}

/// GetKeyboardType の答え (種類 0・1・2 の順): 101・102 キーの機器 (4)、副種類 0、ファンクション
/// キー 12 個 (米国の配列の Windows 実機)。
const KEYBOARD_TYPE: [u32; 3] = [4, 0, 12];

/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: 種類 0・1・2 は [`KEYBOARD_TYPE`] のその値、他の種類は 0。最後のエラーは変えない @test(sake::keyboard keyboard::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
fn get_keyboard_type(_: &mut Windows, _: &mut Env<'_>, _: At, [kind]: [u32; 1]) -> Result<Reply, End> {
    let value = usize::try_from(kind).ok().and_then(|at| KEYBOARD_TYPE.get(at)).copied().unwrap_or(0);
    Ok(Reply::Return(value))
}
