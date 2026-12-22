//! 字を打つキー (VkKeyScanA・VkKeyScanW・VkKeyScanExA・VkKeyScanExW)、キーの名前 (GetKeyNameTextA・GetKeyNameTextW)、
//! 配列の一覧と切り替え (GetKeyboardLayoutList・ActivateKeyboardLayout)。
//!
//! Windows 実機 (guest/keynames.golden、米国の配列だけの CI) で測った規則:
//! - VkKeyScan は表 ([`typed_by`]) の答え (下位のバイトが仮想キー、上位のバイトが修飾)。打てない字は 0xFFFF。A の 0x80 以上の
//!   バイトは打てない。最後のエラーは変えない。
//! - GetKeyNameText は表 ([`key_name`]) の名前を大きさ - 1 文字で切り、0 で終えて文字の数を返す。名前が無ければ 0。A は名前が
//!   無くても大きさが 0 でも終わりの 0 を書き、W はどちらでも何も書かない。負の大きさは 0 で失敗し、W は ERROR_NOACCESS、A は
//!   -1 が ERROR_NOT_ENOUGH_MEMORY (何も書かない)、0x80000000 が ERROR_NOACCESS (終わりの 0 は書く)。
//! - 配列の一覧は米国の配列の一つ。入れ物が NULL なら数だけを返す。入れ物があって数が 0 なら ERROR_NOACCESS、-1 なら
//!   ERROR_NOT_ENOUGH_MEMORY で、何も書かずに 0。
//! - 切り替えは、米国の配列 (HKL でも言語の番号 0x0409 でも) と HKL_PREV・HKL_NEXT なら前の配列 (米国の配列) を返し、入れていない
//!   配列なら 0 を返す。最後のエラーは変えず、焦点のあるウィンドウにもメッセージは届かない。

use crate::end::End;
use crate::win::Reply;
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::user32::User;
use crate::win::user32::input::keyboard::{HKL_US, put, us_layout};
use crate::win::user32::layout::{key_name, typed_by};

/// 字を打つキーとキーの名前の関数。
pub static APIS: [Api; 8] = [
    api!(User32, "VkKeyScanA", vk_key_scan_a, crate::win::api::FirstUse::CALLED),
    api!(User32, "VkKeyScanW", vk_key_scan_w, crate::win::api::FirstUse::CALLED),
    api!(User32, "VkKeyScanExA", vk_key_scan_ex_a, crate::win::api::FirstUse::CALLED),
    api!(User32, "VkKeyScanExW", vk_key_scan_ex_w, crate::win::api::FirstUse::CALLED),
    api!(User32, "GetKeyNameTextA", get_key_name_text_a, crate::win::api::FirstUse::CALLED),
    api!(User32, "GetKeyNameTextW", get_key_name_text_w, crate::win::api::FirstUse::CALLED),
    api!(User32, "GetKeyboardLayoutList", get_keyboard_layout_list, crate::win::api::FirstUse::CALLED),
    api!(User32, "ActivateKeyboardLayout", activate_keyboard_layout, crate::win::api::FirstUse::CALLED),
];

/// 打てない字の VkKeyScan の答え (SHORT の -1 を符号拡張した 32 ビット)。
const NOT_TYPED: u32 = 0xFFFF_FFFF;
/// GetKeyNameTextA の測った最大の大きさ (これより大きい一時の入れ物が取れるかは、空いているメモリによる)。
const NAME_ROOM_LIMIT: u32 = 1 << 20;
/// GetKeyNameTextA が、一時の入れ物の大きさ (2 倍) のあふれで 0 バイトを取り、名前を読めずに終わりの 0 を書く大きさ。
const NAME_ROOM_WRAPS: u32 = 0x8000_0000;
/// 負の数の -1。
const MINUS_ONE: u32 = 0xFFFF_FFFF;
/// ActivateKeyboardLayout の測った印 (KLF_REORDER・KLF_SETFORPROCESS・KLF_RESET)。
const ACTIVATE_FLAGS: [u32; 4] = [0, 0x8, 0x100, 0x4000_0000];
/// 切り替えの相手の HKL_PREV・HKL_NEXT・米国の言語の番号・米国の配列。
const US_NAMES: [u32; 4] = [0, 1, 0x0409, HKL_US];

/// 字 `unit` を打つキーの答え。
///
/// # 契約
/// - 後: 打てる字なら仮想キーと修飾、打てない字なら -1 @kani(user_typed_chars_come_back) @test(sake::guests keynames::the_default_host_matches_windows)
///
/// 篩型で絞らない: 字はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u16) -> u32)]
pub(super) fn scan_of(unit: u16) -> u32 {
    typed_by(unit).map_or(NOT_TYPED, u32::from)
}

/// 一バイトの字 `byte` を打つキーの答え。
///
/// # 契約
/// - 後: ASCII なら [`scan_of`]、他は -1 @kani(user_typed_chars_come_back) @test(sake::guests keynames::the_default_host_matches_windows)
///
/// 篩型で絞らない: 字はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u8) -> u32)]
pub(super) fn scan_of_byte(byte: u8) -> u32 {
    if byte.is_ascii() { scan_of(u16::from(byte)) } else { NOT_TYPED }
}

/// VkKeyScanA と VkKeyScanExA。
///
/// # 契約
/// - 拒む: 米国の配列でない HKL は `Unsupported`
/// - 後: 下位のバイトの字を打つキー。引数は char で、上位のバイトは呼ぶ側の残りなので読まない @test(sake::guests keynames::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&str, (u32, u32)) -> Result<Reply, End>)]
fn scan_a(api: &'static str, (text, hkl): (u32, u32)) -> Result<Reply, End> {
    us_layout(api, hkl)?;
    let [byte, ..] = text.to_le_bytes();
    Ok(Reply::Return(scan_of_byte(byte)))
}

/// VkKeyScanW と VkKeyScanExW。
///
/// # 契約
/// - 拒む: 米国の配列でない HKL は `Unsupported`
/// - 後: 下位の語の字を打つキー。引数は WCHAR で、上位の語は呼ぶ側の残りなので読まない @test(sake::guests keynames::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&str, (u32, u32)) -> Result<Reply, End>)]
fn scan_w(api: &'static str, (text, hkl): (u32, u32)) -> Result<Reply, End> {
    us_layout(api, hkl)?;
    let [low, high, ..] = text.to_le_bytes();
    Ok(Reply::Return(scan_of(u16::from_le_bytes([low, high]))))
}

/// # 契約
/// - 拒む: 米国の配列でない HKL は `Unsupported`
/// - 後: 実機の VkKeyScanA と同じ答え @test(sake::guests keynames::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
fn vk_key_scan_a(_: &mut Ctx<'_, '_, User>, (text,): (u32,)) -> Result<Reply, End> {
    scan_a("VkKeyScanA", (text, 0))
}

/// # 契約
/// - 拒む: 米国の配列でない HKL は `Unsupported`
/// - 後: 実機の VkKeyScanW と同じ答え @test(sake::guests keynames::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
fn vk_key_scan_w(_: &mut Ctx<'_, '_, User>, (text,): (u32,)) -> Result<Reply, End> {
    scan_w("VkKeyScanW", (text, 0))
}

/// # 契約
/// - 拒む: 米国の配列でない HKL は `Unsupported`
/// - 後: 実機の VkKeyScanExA と同じ答え @test(sake::guests keynames::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn vk_key_scan_ex_a(_: &mut Ctx<'_, '_, User>, args: (u32, u32)) -> Result<Reply, End> {
    scan_a("VkKeyScanExA", args)
}

/// # 契約
/// - 拒む: 米国の配列でない HKL は `Unsupported`
/// - 後: 実機の VkKeyScanExW と同じ答え @test(sake::guests keynames::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn vk_key_scan_ex_w(_: &mut Ctx<'_, '_, User>, args: (u32, u32)) -> Result<Reply, End> {
    scan_w("VkKeyScanExW", args)
}

/// 名前 `name` のうち、大きさ `room` (終わりの 0 を含む) に入る初めの部分。
///
/// # 契約
/// - 後: `room` - 1 文字までの初めの部分 (`room` が 0 なら空) @kani(user_key_name_fits)
///
/// 篩型で絞らない: 大きさはどの値でも (短い方で切るだけ)
#[flux_rs::spec(fn(&[u8], u32) -> &[u8])]
pub(in crate::win::user32) fn fitting(name: &[u8], room: u32) -> &[u8] {
    let room = crate::guest::host_len(room.saturating_sub(1));
    name.get(..room).unwrap_or(name)
}

/// 書いた文字の数の答え。
///
/// # 契約
/// - 拒む: 32 ビットを超える長さは内部の不変条件の違反
/// - 後: 文字の数
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 長さはどの値でも (写すだけ)
#[flux_rs::spec(fn(usize) -> Result<Reply, End>)]
fn written(count: usize) -> Result<Reply, End> {
    Ok(Reply::Return(u32::try_from(count).map_err(|_| crate::win::state("キーの名前の長さ"))?))
}

/// # 契約
/// - 拒む: -1 と 0x80000000 でない負の大きさか [`NAME_ROOM_LIMIT`] を超える大きさ、書けない場所は `Unsupported`
/// - 後: 名前 (無ければ空) を大きさ - 1 文字で切って 0 で終え (大きさ 0 でも 0 を書く)、文字の数を返す。大きさ -1 は何も書かずに ERROR_NOT_ENOUGH_MEMORY、0x80000000 は空にして ERROR_NOACCESS で、どちらも 0 @test(sake::guests keynames::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前か最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32)) -> Result<Reply, End>)]
fn get_key_name_text_a(ctx: &mut Ctx<'_, '_, User>, (key, text, room): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetKeyNameTextA";
    match room {
        MINUS_ONE => return ctx.fail(WinError::NOT_ENOUGH_MEMORY, 0),
        NAME_ROOM_WRAPS => {
            put(ctx, API, text, &[0])?;
            return ctx.fail(WinError::KEYBOARD_ROOM, 0);
        }
        _ if room > NAME_ROOM_LIMIT => return Err(unsupported(API, User32Case::KeyNameRoom)),
        _ => {}
    }
    let name = fitting(key_name(key).unwrap_or("").as_bytes(), room);
    let mut bytes = name.to_vec();
    bytes.push(0);
    put(ctx, API, text, &bytes)?;
    written(name.len())
}

/// # 契約
/// - 拒む: 書けない場所は `Unsupported`
/// - 後: 名前があって大きさが 0 でなければ、名前を大きさ - 1 文字で切って 0 で終え、文字の数を返す。名前が無いか大きさ 0 なら何も書かずに 0。負の大きさは何も書かずに ERROR_NOACCESS で 0 @test(sake::guests keynames::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前か最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32)) -> Result<Reply, End>)]
fn get_key_name_text_w(ctx: &mut Ctx<'_, '_, User>, (key, text, room): (u32, u32, u32)) -> Result<Reply, End> {
    if room.cast_signed() < 0 {
        return ctx.fail(WinError::KEYBOARD_ROOM, 0);
    }
    let Some(name) = key_name(key) else { return Ok(Reply::Return(0)) };
    if room == 0 {
        return Ok(Reply::Return(0));
    }
    let name = fitting(name.as_bytes(), room);
    let mut bytes = Vec::with_capacity(name.len().saturating_add(1).saturating_mul(2));
    for unit in name {
        bytes.extend([*unit, 0]);
    }
    bytes.extend([0, 0]);
    put(ctx, "GetKeyNameTextW", text, &bytes)?;
    written(name.len())
}

/// # 契約
/// - 拒む: 入れ物のある -1 でない負の数、書けない場所は `Unsupported`
/// - 後: 配列の数 1。入れ物があれば米国の配列の HKL を一つ書く。入れ物があって数が 0 なら ERROR_NOACCESS、-1 なら ERROR_NOT_ENOUGH_MEMORY で、何も書かずに 0 @test(sake::guests keynames::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 一覧か最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn get_keyboard_layout_list(ctx: &mut Ctx<'_, '_, User>, (count, list): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetKeyboardLayoutList";
    match listing(count, list != 0) {
        Listing::Counted => {}
        Listing::Written => put(ctx, API, list, &HKL_US.to_le_bytes())?,
        Listing::Refused(error) => return ctx.fail(error, 0),
        Listing::Unmeasured => return Err(unsupported(API, User32Case::NegativeLayoutCount)),
    }
    Ok(Reply::Return(1))
}

/// GetKeyboardLayoutList がすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Listing {
    /// 数だけを返す。
    Counted,
    /// 配列を一つ書いて数を返す。
    Written,
    /// 何も書かずに失敗する。
    Refused(WinError),
    /// 測っていない負の数。
    Unmeasured,
}

/// 入れ物の数 `count` と、入れ物があるか `room` での GetKeyboardLayoutList のすること。
///
/// # 契約
/// - 後: 入れ物が無ければ数だけ、数が正なら一つ書く、0 と -1 は失敗、他の負の数は測っていない @kani(user_layout_listing) @test(sake::guests keynames::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32, bool) -> Listing)]
pub(super) const fn listing(count: u32, room: bool) -> Listing {
    match count {
        _ if !room => Listing::Counted,
        0 => Listing::Refused(WinError::KEYBOARD_ROOM),
        MINUS_ONE => Listing::Refused(WinError::NOT_ENOUGH_MEMORY),
        _ if count.cast_signed() < 0 => Listing::Unmeasured,
        _ => Listing::Written,
    }
}

/// 切り替えの相手 `hkl` への ActivateKeyboardLayout の答え。
///
/// # 契約
/// - 後: 米国の配列・その言語の番号・HKL_PREV・HKL_NEXT なら前の配列 (米国の配列)、入れていない配列なら 0 @kani(user_layout_switch) @test(sake::guests keynames::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32) -> u32)]
pub(super) fn switched(hkl: u32) -> u32 {
    if US_NAMES.contains(&hkl) { HKL_US } else { 0 }
}

/// # 契約
/// - 拒む: 測っていない印は `Unsupported`
/// - 後: 米国の配列・その言語の番号・HKL_PREV・HKL_NEXT なら前の配列 (米国の配列) の HKL、入れていない配列なら 0。最後のエラーは変えない @test(sake::guests keynames::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn activate_keyboard_layout(_: &mut Ctx<'_, '_, User>, (hkl, flags): (u32, u32)) -> Result<Reply, End> {
    if !ACTIVATE_FLAGS.contains(&flags) {
        return Err(unsupported("ActivateKeyboardLayout", User32Case::OtherLayoutFlags));
    }
    Ok(Reply::Return(switched(hkl)))
}
