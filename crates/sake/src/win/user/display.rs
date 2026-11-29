//! 画面の設定: EnumDisplaySettingsA。
//!
//! 画面は 1024x768 の 32 ビットの一つの設定だけを持つ (guest/screen.golden の Windows 実機)。SDL 1.2 の
//! DIB_VideoInit は今の設定と、番号の順の全ての設定を読む。

use super::input::SCREEN;
use crate::end::End;
use crate::guest::Va;
use crate::win::api::{Api, At, FALSE, TRUE, api, unsupported};
use crate::win::{Env, Reply, Windows, access_violation};

/// 画面の設定の関数。
pub static APIS: [Api; 1] = [
    api!("user32", "EnumDisplaySettingsA", enum_display_settings_a, 3),
];

/// ENUM_CURRENT_SETTINGS。
const ENUM_CURRENT_SETTINGS: u32 = 0xFFFF_FFFF;
/// DEVMODEA の大きさ。
const DEVMODE_SIZE: u32 = 156;
/// DEVMODEA の dmSize と dmBitsPerPel の位置。
const DM_SIZE: u32 = 36;
const DM_BITS: u32 = 104;
/// dmFields: DM_BITSPERPEL・DM_PELSWIDTH・DM_PELSHEIGHT・DM_DISPLAYFLAGS・DM_DISPLAYFREQUENCY。
const FIELDS: u32 = 0x005C_0000;
/// 画面のビット数と書き換えの周波数。
const BITS: u32 = 32;
const FREQUENCY: u32 = 60;

/// # 契約
/// - 前: なし
/// - 拒む: NULL 以外の装置名なら `End`
/// - 後: 今の設定 (ENUM_CURRENT_SETTINGS) か番号 0 なら、DEVMODEA の dmSize・dmDriverExtra・dmFields と dmBitsPerPel から dmDisplayFrequency まで (32 ビット、1024x768、60 Hz) を書いて TRUE。1 からの番号は何も書かずに FALSE (最後のエラーは変えない)。書けなければ access violation
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
fn enum_display_settings_a(win: &mut Windows, env: &mut Env<'_>, at: At, [device, mode, devmode]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "EnumDisplaySettingsA";
    if device != 0 {
        return Err(unsupported(API, "NULL 以外の装置名"));
    }
    if mode != ENUM_CURRENT_SETTINGS && mode != 0 {
        return Ok(Reply::Return(FALSE));
    }
    let head = [DEVMODE_SIZE, FIELDS];
    let tail = [BITS, SCREEN.x.cast_unsigned(), SCREEN.y.cast_unsigned(), 0, FREQUENCY];
    let base = Va::new(devmode);
    let written = env.mem(win.process, |mem| {
        let head: Vec<u8> = head.iter().flat_map(|word| word.to_le_bytes()).collect();
        let tail: Vec<u8> = tail.iter().flat_map(|word| word.to_le_bytes()).collect();
        mem.write(base.wrapping_add(DM_SIZE), &head)?;
        mem.write(base.wrapping_add(DM_BITS), &tail)
    })?;
    match written {
        Ok(()) => Ok(Reply::Return(TRUE)),
        Err(fault) => Ok(Reply::Raise(access_violation(at.eip, fault))),
    }
}
