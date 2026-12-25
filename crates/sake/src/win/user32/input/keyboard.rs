//! キーボードの配列の関数 (GetKeyboardLayout・GetKeyboardLayoutNameA・LoadKeyboardLayoutA・
//! GetKeyboardState・SetKeyboardState・MapVirtualKey・ToAscii・ToUnicode・GetKeyboardType)。
//!
//! 配列は米国の配列 (kbdus、HKL 0x04090409、名前 "00000409") の一つだけで、全てのスレッドが使う。
//! 文字は [`crate::win::user32::input::keys::us_char`]、走査コードは [`crate::win::user32::layout`] (guest/keyboard.golden・
//! guest/keynames.golden)。A と W、Ex の有り無しは同じ答え。
//!
//! 仮想キーは下位のバイトだけ、走査コードは離した印 (0x8000) だけを見る (guest/keypacket.golden)。VK_PACKET だけは仮想キーの
//! 下位の語が 0xE7 で走査コードの下位のバイトが 0 のときに文字 0 になり、他の走査コードでは文字にならない。

use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use crate::win::abi::{self, Guest};
use crate::win::user32::input::keys::{Keys, VK_PACKET, us_char};
use crate::win::user32::layout::{Mapping, map};
use crate::end::End;
use crate::guest::Va;
use crate::host::Vk;
use crate::win::api::{Api, TRUE, api, unsupported};
use crate::win::error::WinError;
use crate::win::Reply;

/// キーボードの配列の関数。
pub static APIS: [Api; 14] = [
    api!(User32, "GetKeyboardLayout", get_keyboard_layout, crate::win::api::FirstUse::BOTH),
    api!(User32, "GetKeyboardLayoutNameA", get_keyboard_layout_name_a),
    api!(User32, "LoadKeyboardLayoutA", load_keyboard_layout_a, loads Unmeasured),
    api!(User32, "GetKeyboardState", get_keyboard_state),
    api!(User32, "SetKeyboardState", set_keyboard_state),
    api!(User32, "MapVirtualKeyExA", map_virtual_key_ex_a, crate::win::api::FirstUse::CALLED),
    api!(User32, "MapVirtualKeyA", map_virtual_key_a, crate::win::api::FirstUse::CALLED),
    api!(User32, "MapVirtualKeyW", map_virtual_key_w, crate::win::api::FirstUse::CALLED),
    api!(User32, "MapVirtualKeyExW", map_virtual_key_ex_w, crate::win::api::FirstUse::CALLED),
    api!(User32, "ToAscii", to_ascii, crate::win::api::FirstUse::CALLED),
    api!(User32, "ToAsciiEx", to_ascii_ex, crate::win::api::FirstUse::CALLED),
    api!(User32, "ToUnicode", to_unicode, crate::win::api::FirstUse::CALLED),
    api!(User32, "ToUnicodeEx", to_unicode_ex, crate::win::api::FirstUse::CALLED),
    api!(User32, "GetKeyboardType", get_keyboard_type, crate::win::api::FirstUse::BOTH),
];

/// 米国の配列の HKL。
pub(super) const HKL_US: u32 = 0x0409_0409;

/// 入力の言語 (配列の下の語)。クリップボードの CF_LOCALE に入る。
///
/// # 契約
/// - 後: 米国の英語 0x0409 @test(sake::guests clipboard2::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値は一つだけ
#[flux_rs::spec(fn() -> u32)]
pub(in crate::win::user32) const fn language() -> u32 {
    HKL_US & 0xFFFF
}

/// 米国の配列の名前 (0 で終わる)。
const NAME_US: &[u8; 9] = b"00000409\0";
/// LoadKeyboardLayoutA の扱う印 (KLF_ACTIVATE・KLF_SUBSTITUTE_OK・KLF_NOTELLSHELL)。
const KLF_KNOWN: u32 = 0x0001 | 0x0002 | 0x0080;
/// 走査コードの、キーを離した印。
const KEY_UP: u32 = 0x8000;
/// ToUnicode の場所の長さの上限 (WCHAR の数)。
const UNICODE_LIMIT: u32 = 256;

/// # 契約
/// - 拒む: 呼んだスレッドでないスレッドの番号は `Unsupported`
/// - 後: 0 か呼んだスレッドの番号なら米国の配列の HKL @test(sake::guests keyboard::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
fn get_keyboard_layout(ctx: &mut Ctx<'_, '_, User>, (thread,): (u32,)) -> Result<Reply, End> {
    let at = ctx.at();
    let own = super::own_thread_is(ctx.core(), at.thread, thread);
    if thread != 0 && !own {
        return Err(unsupported("GetKeyboardLayout", User32Case::ForeignThreadId));
    }
    Ok(Reply::Return(HKL_US))
}

/// # 契約
/// - 拒む: 書けない場所は `Unsupported`
/// - 後: 米国の配列の名前 "00000409" を書いて TRUE @test(sake::guests keyboard::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
fn get_keyboard_layout_name_a(ctx: &mut Ctx<'_, '_, User>, (out,): (u32,)) -> Result<Reply, End> {
    abi::write_bytes(ctx.core().process, ctx.env(), Va::new(out), NAME_US).or_fault()?.map_err(|_| unsupported("GetKeyboardLayoutNameA", User32Case::UnwritablePlace))?;
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: 米国の配列でない名前、読めない名前、KLF_ACTIVATE・KLF_SUBSTITUTE_OK・KLF_NOTELLSHELL 以外の印は `Unsupported`
/// - 後: 米国の配列の HKL。最後のエラーを 0 にする @test(sake::guests keyboard::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn load_keyboard_layout_a(ctx: &mut Ctx<'_, '_, User>, (name, flags): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "LoadKeyboardLayoutA";
    if flags & !KLF_KNOWN != 0 {
        return Err(unsupported(API, User32Case::OtherLayoutFlags));
    }
    let text = abi::read_c_string(ctx.core().process, ctx.env(), Va::new(name), NAME_US.len()).or_fault()?.map_err(|_| unsupported(API, User32Case::UnreadableName))?;
    let us = NAME_US.strip_suffix(b"\0").unwrap_or(NAME_US);
    if text.as_deref() != Some(us) {
        return Err(unsupported(API, User32Case::NonUsLayoutName));
    }
    // Windows 実機は最後のエラーを 0 にする。
    ctx.fail(WinError::SUCCESS, HKL_US)
}

/// # 契約
/// - 拒む: 書けない場所は `Unsupported`
/// - 後: 呼んだスレッドの同期のキーの状態 (待ち行列が無ければ [`QUEUELESS`]) の 256 バイトを書いて TRUE @test(sake::guests keyboard::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
fn get_keyboard_state(ctx: &mut Ctx<'_, '_, User>, (out,): (u32,)) -> Result<Reply, End> {
    let at = ctx.at();
    let bytes = ctx.dll().queues.get(&at.thread).map_or_else(queueless, |queue| queue.keys.bytes());
    abi::write_bytes(ctx.core().process, ctx.env(), Va::new(out), &bytes).or_fault()?.map_err(|_| unsupported("GetKeyboardState", User32Case::UnwritablePlace))?;
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: 256 バイトを読めなければ `Unsupported`。待ち行列を作る kome の失敗なら `End`
/// - 後: 呼んだスレッドだけの同期のキーの状態を [`Keys::set_from`] の形にして TRUE (最後のエラーは変えない)。待ち行列の無いスレッドには待ち行列を作る @test(sake::guests kbstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 待ち行列を作る途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
fn set_keyboard_state(ctx: &mut Ctx<'_, '_, User>, (state,): (u32,)) -> Result<Reply, End> {
    let thread = ctx.at().thread;
    let mut bytes = [0u8; 256];
    abi::read_into(ctx.core().process, ctx.env(), Va::new(state), &mut bytes).or_fault()?.map_err(|_| unsupported("SetKeyboardState", User32Case::UnreadableKeyState))?;
    crate::win::user32::msg::ensure_queue_in(ctx, thread)?;
    crate::win::user32::msg::queue(ctx.dll_mut(), thread)?.keys = Keys::set_from(bytes);
    Ok(Reply::Return(TRUE))
}

/// 待ち行列の無いスレッドの GetKeyboardState の切り替えの印 (Windows 実機: VK_RBUTTON と
/// 0xF0・0xF3・0xF6・0xFB の切り替えの印が立っている)。
const QUEUELESS: [u8; 5] = [0x02, 0xF0, 0xF3, 0xF6, 0xFB];

/// 待ち行列の無いスレッドのキーの状態。
///
/// # 契約
/// - 後: [`QUEUELESS`] の仮想キーだけ切り替えの印 (1)、他は 0 の 256 バイト @test(sake::guests keyboard::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (読み書きするか返すだけ)
#[flux_rs::spec(fn() -> [u8; 256])]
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
/// - 拒む: 0 と米国の配列でない HKL は `Unsupported`
/// - 後: 米国の配列である
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&str, u32) -> Result<(), End>)]
pub(super) fn us_layout(api: &'static str, hkl: u32) -> Result<(), End> {
    if hkl != 0 && hkl != HKL_US {
        return Err(unsupported(api, User32Case::NonUsLayout));
    }
    Ok(())
}

/// MapVirtualKey の四つの形。
///
/// # 契約
/// - 拒む: 米国の配列でない HKL は `Unsupported`
/// - 後: 米国の配列の対応 (無ければ 0)。0 から 4 でない種類と、文字の無い仮想キーの文字は、最後のエラーを ERROR_INVALID_PARAMETER にして 0 @test(sake::guests keynames::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&str, &mut Ctx<User>, (u32, u32, u32)) -> Result<Reply, End>)]
fn map_virtual_key(api: &'static str, ctx: &mut Ctx<'_, '_, User>, (code, kind, hkl): (u32, u32, u32)) -> Result<Reply, End> {
    us_layout(api, hkl)?;
    if let Some(mapping) = Mapping::from_code(kind)
        && let Some(value) = map(code, mapping)
    {
        return Ok(Reply::Return(value));
    }
    ctx.fail(WinError::INVALID_PARAMETER, 0)
}

/// # 契約
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機の MapVirtualKeyA と同じ答え @test(sake::guests keynames::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーか答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn map_virtual_key_a(ctx: &mut Ctx<'_, '_, User>, (code, kind): (u32, u32)) -> Result<Reply, End> {
    map_virtual_key("MapVirtualKeyA", ctx, (code, kind, 0))
}

/// # 契約
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機の MapVirtualKeyW と同じ答え @test(sake::guests keynames::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーか答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn map_virtual_key_w(ctx: &mut Ctx<'_, '_, User>, (code, kind): (u32, u32)) -> Result<Reply, End> {
    map_virtual_key("MapVirtualKeyW", ctx, (code, kind, 0))
}

/// # 契約
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機の MapVirtualKeyExA と同じ答え @test(sake::guests keynames::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーか答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32)) -> Result<Reply, End>)]
fn map_virtual_key_ex_a(ctx: &mut Ctx<'_, '_, User>, args: (u32, u32, u32)) -> Result<Reply, End> {
    map_virtual_key("MapVirtualKeyExA", ctx, args)
}

/// # 契約
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機の MapVirtualKeyExW と同じ答え @test(sake::guests keynames::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーか答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32)) -> Result<Reply, End>)]
fn map_virtual_key_ex_w(ctx: &mut Ctx<'_, '_, User>, args: (u32, u32, u32)) -> Result<Reply, End> {
    map_virtual_key("MapVirtualKeyExW", ctx, args)
}

/// 仮想キー `vk` と走査コード `scan` を、キーの状態 `keys` で文字にする。
///
/// # 契約
/// - 拒む: 離したキー (走査コードの 0x8000)、文字の無いキーなら `None`
/// - 後: 仮想キーの下位の語が VK_PACKET なら、走査コードの下位のバイトが 0 のときだけ文字 0。他は仮想キーの下位のバイトの米国の配列の文字 @test(sake::guests keypacket::the_default_host_matches_windows) @kani(user_typed_ignored_bits)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u32, u32, &Keys) -> Option<u8>)]
pub(in crate::win::user32) fn typed(vk: u32, scan: u32, keys: &Keys) -> Option<u8> {
    let ([vk, middle, _, _], [scan_code, _, _, _]) = (vk.to_le_bytes(), scan.to_le_bytes());
    if scan & KEY_UP != 0 {
        return None;
    }
    if middle == 0 && vk == VK_PACKET.0 {
        return if scan_code == 0 { Some(0) } else { None };
    }
    us_char(Vk(vk), keys)
}

/// 渡されたキーの状態で仮想キーを文字にする。
///
/// # 契約
/// - 拒む: 読めない状態は `Unsupported`
/// - 後: [`typed`] の答え
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 状態を読む途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32, u32, u32) -> Result<Option<u8>, End>)]
fn translate(ctx: &mut Ctx<'_, '_, User>, api: &'static str, vk: u32, scan: u32, state: u32) -> Result<Option<u8>, End> {
    let mut bytes = [0u8; 256];
    abi::read_into(ctx.core().process, ctx.env(), Va::new(state), &mut bytes).or_fault()?.map_err(|_| unsupported(api, User32Case::UnreadableKeyState))?;
    Ok(typed(vk, scan, &Keys::from_bytes(bytes)))
}

/// 書く (書けなければ止める)。
///
/// # 契約
/// - 拒む: 書けない場所は `Unsupported`
/// - 後: `out` に `bytes` を書く
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32, &[u8]) -> Result<(), End>)]
pub(super) fn put(ctx: &mut Ctx<'_, '_, User>, api: &'static str, out: u32, bytes: &[u8]) -> Result<(), End> {
    abi::write_bytes(ctx.core().process, ctx.env(), Va::new(out), bytes).or_fault()?.map_err(|_| unsupported(api, User32Case::UnwritablePlace))
}

/// ToAscii と ToAsciiEx。
///
/// # 契約
/// - 拒む: メニューの印、読めない状態、書けない場所、米国の配列でない HKL は `Unsupported`
/// - 後: 押したキーが文字になれば WORD の下位のバイトだけに書いて 1、離したキーか文字にならなければ何も書かずに 0 @test(sake::guests keyboard::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 状態を読むか書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&str, &mut Ctx<User>, (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn ascii(api: &'static str, ctx: &mut Ctx<'_, '_, User>, (vk, scan, state, out, flags, hkl): (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    us_layout(api, hkl)?;
    if flags != 0 {
        return Err(unsupported(api, User32Case::MenuCheckMark));
    }
    let Some(char) = translate(ctx, api, vk, scan, state)? else { return Ok(Reply::Return(0)) };
    put(ctx, api, out, &[char])?;
    Ok(Reply::Return(1))
}

/// # 契約
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機の ToAscii と同じ答え @test(sake::guests keynames::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーか答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn to_ascii(ctx: &mut Ctx<'_, '_, User>, (vk, scan, state, out, flags): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    ascii("ToAscii", ctx, (vk, scan, state, out, flags, 0))
}

/// # 契約
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機の ToAsciiEx と同じ答え @test(sake::guests keynames::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーか答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn to_ascii_ex(ctx: &mut Ctx<'_, '_, User>, args: (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    ascii("ToAsciiEx", ctx, args)
}

/// ToUnicode と ToUnicodeEx。
///
/// # 契約
/// - 拒む: 印、長さが 0 か 256 を超える場所、読めない状態、書けない場所、米国の配列でない HKL は `Unsupported`
/// - 後: 場所の全てを 0 にし、押したキーが文字になれば UTF-16 の一文字を先頭に書いて 1、離したキーか文字にならなければ 0 @test(sake::guests keyboard::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 状態を読むか書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&str, &mut Ctx<User>, (u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn unicode(api: &'static str, ctx: &mut Ctx<'_, '_, User>, (vk, scan, state, out, len, flags, hkl): (u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    us_layout(api, hkl)?;
    if flags != 0 {
        return Err(unsupported(api, User32Case::Mark));
    }
    if len == 0 || len > UNICODE_LIMIT {
        return Err(unsupported(api, User32Case::PlaceZeroOrOver256));
    }
    let char = translate(ctx, api, vk, scan, state)?;
    let units = usize::try_from(len).map_err(|_| crate::win::state("長さ"))?;
    let mut bytes = vec![0u8; units.saturating_mul(2)];
    if let (Some(char), Some(first)) = (char, bytes.first_mut()) {
        *first = char;
    }
    put(ctx, api, out, &bytes)?;
    Ok(Reply::Return(u32::from(char.is_some())))
}

/// # 契約
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機の ToUnicode と同じ答え @test(sake::guests keynames::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーか答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn to_unicode(ctx: &mut Ctx<'_, '_, User>, (vk, scan, state, out, len, flags): (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    unicode("ToUnicode", ctx, (vk, scan, state, out, len, flags, 0))
}

/// # 契約
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機の ToUnicodeEx と同じ答え @test(sake::guests keynames::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーか答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn to_unicode_ex(ctx: &mut Ctx<'_, '_, User>, args: (u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    unicode("ToUnicodeEx", ctx, args)
}

/// GetKeyboardType の答え (種類 0・1・2 の順): 101・102 キーの機器 (4)、副種類 0、ファンクション
/// キー 12 個 (米国の配列の Windows 実機)。
const KEYBOARD_TYPE: [u32; 3] = [4, 0, 12];

/// # 契約
/// - 拒む: なし
/// - 後: 種類 0・1・2 は [`KEYBOARD_TYPE`] のその値、他の種類は 0。最後のエラーは変えない @test(sake::guests keyboard::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
fn get_keyboard_type(_: &mut Ctx<'_, '_, User>, (kind,): (u32,)) -> Result<Reply, End> {
    let value = usize::try_from(kind).ok().and_then(|at| KEYBOARD_TYPE.get(at)).copied().unwrap_or(0);
    Ok(Reply::Return(value))
}
