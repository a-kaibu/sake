//! HID の装置の種類の GUID (hid の `HidD_GetHidGuid`)。Windows 実機 (808、guest/netmisc.golden の hid) で測った。
//! 最後のエラーは変えない。

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, api};
use crate::win::ctx::Ctx;
use crate::win::hid::Hid;

/// HID の GUID の関数。
pub static APIS: [Api; 1] = [
    api!(Hid, "HidD_GetHidGuid", hid_d_get_hid_guid, loads Unmeasured),
];

/// GUID_DEVINTERFACE_HID ({4D1E55B2-F16F-11CF-88CB-001111000030}) のメモリの並び。
const INTERFACE: [u8; 16] = [0xB2, 0x55, 0x1E, 0x4D, 0x6F, 0xF1, 0xCF, 0x11, 0x88, 0xCB, 0x00, 0x11, 0x11, 0x00, 0x00, 0x30];

/// `HidD_GetHidGuid(受け取り先)`。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 受け取り先に [`INTERFACE`] を書く。書けなければ access violation @test(sake::guests netmisc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Hid>, (u32,)) -> Result<Reply, End>)]
fn hid_d_get_hid_guid(ctx: &mut Ctx<'_, '_, Hid>, (out,): (u32,)) -> Result<Reply, End> {
    Ok(match ctx.write_or_raise(Va::new(out), &INTERFACE)? {
        Ok(()) => Reply::Return(0),
        Err(raised) => raised,
    })
}

#[cfg(kani)]
mod proofs;
