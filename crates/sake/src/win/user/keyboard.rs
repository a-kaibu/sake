//! キーボードの配列の関数 (GetKeyboardLayout・GetKeyboardLayoutNameA・LoadKeyboardLayoutA・
//! GetKeyboardState・MapVirtualKeyExA・ToAsciiEx・ToUnicode)。
//!
//! 配列は米国の配列 (kbdus、HKL 0x04090409、名前 "00000409") の一つだけで、全てのスレッドが使う。
//! 文字は [`super::keys::us_char`]、走査コードは [`super::layout`] (guest/keyboard.golden)。

use super::keys::{Keys, us_char};
use super::layout::{Mapping, map};
use crate::end::End;
use crate::guest::Va;
use crate::host::Vk;
use crate::win::api::{Api, At, TRUE, api, unsupported};
use crate::win::{Env, Reply, Windows};

/// キーボードの配列の関数。
pub static APIS: [Api; 7] = [
    api!("user32", "GetKeyboardLayout", get_keyboard_layout, 1),
    api!("user32", "GetKeyboardLayoutNameA", get_keyboard_layout_name_a, 1),
    api!("user32", "LoadKeyboardLayoutA", load_keyboard_layout_a, 2),
    api!("user32", "GetKeyboardState", get_keyboard_state, 1),
    api!("user32", "MapVirtualKeyExA", map_virtual_key_ex_a, 3),
    api!("user32", "ToAsciiEx", to_ascii_ex, 6),
    api!("user32", "ToUnicode", to_unicode, 6),
];

/// 米国の配列の HKL。
const HKL_US: u32 = 0x0409_0409;
/// 米国の配列の名前 (0 で終わる)。
const NAME_US: &[u8; 9] = b"00000409\0";
/// LoadKeyboardLayoutA の扱う印 (KLF_ACTIVATE・KLF_SUBSTITUTE_OK・KLF_NOTELLSHELL)。
const KLF_KNOWN: u32 = 0x0001 | 0x0002 | 0x0080;

/// # 契約
/// - 前: なし
/// - 拒む: 呼んだスレッドでないスレッドの番号は `Unsupported`
/// - 後: 0 か呼んだスレッドの番号なら米国の配列の HKL @test(the_default_host_matches_windows)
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
/// - 後: 米国の配列の名前 "00000409" を書いて TRUE @test(the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
fn get_keyboard_layout_name_a(win: &mut Windows, env: &mut Env<'_>, _: At, [out]: [u32; 1]) -> Result<Reply, End> {
    env.mem(win.process, |mem| mem.write(Va::new(out), NAME_US))?.map_err(|_| unsupported("GetKeyboardLayoutNameA", "書けない場所"))?;
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 前: なし
/// - 拒む: 米国の配列でない名前、読めない名前、KLF_ACTIVATE・KLF_SUBSTITUTE_OK・KLF_NOTELLSHELL 以外の印は `Unsupported`
/// - 後: 米国の配列の HKL @test(the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 名前を読む途中で止まる
fn load_keyboard_layout_a(win: &mut Windows, env: &mut Env<'_>, _: At, [name, flags]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "LoadKeyboardLayoutA";
    if flags & !KLF_KNOWN != 0 {
        return Err(unsupported(API, "KLF_ACTIVATE・KLF_SUBSTITUTE_OK・KLF_NOTELLSHELL 以外の印"));
    }
    let text = env.mem(win.process, |mem| mem.read_c_string(Va::new(name), NAME_US.len()))?.map_err(|_| unsupported(API, "読めない名前"))?;
    let us = NAME_US.strip_suffix(b"\0").unwrap_or(NAME_US);
    if text.as_deref() != Some(us) {
        return Err(unsupported(API, "米国の配列でない名前"));
    }
    Ok(Reply::Return(HKL_US))
}

/// # 契約
/// - 前: なし
/// - 拒む: 書けない場所は `Unsupported`
/// - 後: 呼んだスレッドの同期のキーの状態 (待ち行列が無ければ全て 0) の 256 バイトを書いて TRUE @test(the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
fn get_keyboard_state(win: &mut Windows, env: &mut Env<'_>, at: At, [out]: [u32; 1]) -> Result<Reply, End> {
    let bytes = win.user.queues.get(&at.thread).map_or([0; 256], |queue| queue.keys.bytes());
    env.mem(win.process, |mem| mem.write(Va::new(out), &bytes))?.map_err(|_| unsupported("GetKeyboardState", "書けない場所"))?;
    Ok(Reply::Return(TRUE))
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
/// - 後: 米国の配列の対応 (無ければ 0) @test(the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
fn map_virtual_key_ex_a(_: &mut Windows, _: &mut Env<'_>, _: At, [code, kind, hkl]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "MapVirtualKeyExA";
    us_layout(API, hkl)?;
    let mapping = Mapping::from_code(kind).ok_or(unsupported(API, "0 から 3 でない種類"))?;
    Ok(Reply::Return(map(code, mapping)))
}

/// 渡されたキーの状態で仮想キーを文字にして書く。
///
/// # 契約
/// - 前: なし
/// - 拒む: 256 以上の仮想キー、読めない状態、書けない場所は `Unsupported`
/// - 後: 米国の配列の文字になれば `out` へ 16 ビットで書いて 1、ならなければ書かずに 0
/// - 変える: env
/// - 失敗: 変えうる env — 状態を読むか書く途中で止まる
fn translate(win: &Windows, env: &mut Env<'_>, api: &'static str, vk: u32, state: u32, out: u32) -> Result<Reply, End> {
    let vk = u8::try_from(vk).map_err(|_| unsupported(api, "256 以上の仮想キー"))?;
    let mut bytes = [0u8; 256];
    env.mem(win.process, |mem| mem.read(Va::new(state), &mut bytes))?.map_err(|_| unsupported(api, "読めないキーの状態"))?;
    let Some(char) = us_char(Vk(vk), &Keys::from_bytes(bytes)) else { return Ok(Reply::Return(0)) };
    env.mem(win.process, |mem| mem.write(Va::new(out), &u16::from(char).to_le_bytes()))?.map_err(|_| unsupported(api, "書けない場所"))?;
    Ok(Reply::Return(1))
}

/// # 契約
/// - 前: なし
/// - 拒む: メニューの印、256 以上の仮想キー、読めない状態、書けない場所、米国の配列でない HKL は `Unsupported`
/// - 後: 文字になれば (離したキーも) WORD に書いて 1、ならなければ何も書かずに 0 @test(the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 状態を読むか書く途中で止まる
fn to_ascii_ex(win: &mut Windows, env: &mut Env<'_>, _: At, [vk, _scan, state, out, flags, hkl]: [u32; 6]) -> Result<Reply, End> {
    const API: &str = "ToAsciiEx";
    us_layout(API, hkl)?;
    if flags != 0 {
        return Err(unsupported(API, "メニューの印"));
    }
    translate(win, env, API, vk, state, out)
}

/// # 契約
/// - 前: なし
/// - 拒む: 印、長さ 0 の場所、256 以上の仮想キー、読めない状態、書けない場所は `Unsupported`
/// - 後: 文字になれば (離したキーも) UTF-16 の一文字を書いて 1、ならなければ何も書かずに 0 @test(the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 状態を読むか書く途中で止まる
fn to_unicode(win: &mut Windows, env: &mut Env<'_>, _: At, [vk, _scan, state, out, len, flags]: [u32; 6]) -> Result<Reply, End> {
    const API: &str = "ToUnicode";
    if flags != 0 {
        return Err(unsupported(API, "印"));
    }
    if len == 0 {
        return Err(unsupported(API, "長さ 0 の場所"));
    }
    translate(win, env, API, vk, state, out)
}
