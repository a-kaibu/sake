//! 利用者の名前 (advapi32 の `GetUserNameA`・`W`)。
//!
//! 利用者は shell32 の特別なフォルダー (`C:\Users\sake\...`) と同じ `sake`。

#[cfg(kani)]
mod proofs;

use sake_save::Save;
use sake::end::End;
use sake::guest::{Ptr, Va};
use sake::win::{Core, Reply, Windows};
use sake::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::Advapi32;
use crate::cases::Advapi32Case;
use sake::win::ctx::{Borrowed, Ctx, DllState, SetsLastError, Within};
use sake::win::leaf::Loans;
use sake::win::error::WinError;

/// 利用者の関数の状態。最後のエラーを書くので、書かないレジストリ ([`crate::Advapi32`]) と型を分ける。
#[derive(Debug, Default, Save)]
pub struct Account;

impl DllState for Account {
    type Lent = Advapi32;

    type Side = Within;

    type Under = Within;

    fn lend<'l>(loans: &'l mut Loans<'_>, process: kome::ProcessId) -> Option<Borrowed<'l, Account>> {
        Advapi32::lend(loans, process)
    }

    fn split<'a>(win: &'a mut Windows, lent: &'a mut Advapi32) -> (&'a mut Self, &'a mut Core) {
        (&mut lent.account, &mut win.core)
    }

    fn of<'a>(_: &'a Windows, lent: &'a Advapi32) -> &'a Self {
        &lent.account
    }
}

impl SetsLastError for Account {}

/// 利用者の名前の関数。
pub static APIS: [Api; 2] = [
    api!(Advapi32, "GetUserNameA", portable get_user_name_a, loads UserName),
    api!(Advapi32, "GetUserNameW", portable get_user_name_w, loads UserName),
];

/// 利用者の名前 (終わりの 0 を含む)。
const USER_NAME: [u8; 5] = *b"sake\0";
/// [`USER_NAME`] の長さ。
pub(super) const NAME_SIZE: u32 = 5;
const _: () = assert!(USER_NAME.len() == 5, "名前の長さは NAME_SIZE");

/// 収まらないときに大きさへ書く値: 要る長さの倍 (Windows 実機 guest/username.golden の short・one・zero の twice)。
const SHORT_SIZE: u32 = NAME_SIZE * 2;

/// 大きさ `room` の入れ物に名前が収まるか。
///
/// # 契約
/// - 後: 終わりの 0 までの長さより小さくなければ真 (Windows 実機 guest/username.golden の exact・short) @test(sake::guests username::the_default_host_matches_windows) @kani(account_name_room)
pub(super) const fn fits(room: u32) -> bool {
    room >= NAME_SIZE
}

/// 入れ物と大きさの番地。
///
/// # 契約
/// - 拒む: 低い 4 GiB の外の番地は `Unsupported`
fn near(buffer: Ptr, size: Ptr) -> Result<(Va, Va), End> {
    buffer.near().zip(size.near()).ok_or_else(|| unsupported("GetUserName", Advapi32Case::UnreadableArgs))
}

/// # 契約
/// - 拒む: 大きさを読み書きできないか、収まる入れ物へ書けなければ access violation
/// - 後: 収まれば名前と終わりの 0 を書き、大きさへ書いた長さを書いて TRUE、最後のエラーは変えない。収まらなければ入れ物に触れず、大きさへ要る長さの倍 ([`SHORT_SIZE`]) を書いて ERROR_INSUFFICIENT_BUFFER で FALSE @test(sake::guests username::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 名前を書いた後で大きさを書けない
#[flux_rs::spec(fn(&mut Ctx<Account>, (Ptr, Ptr)) -> Result<Reply, End>)]
fn get_user_name_a(ctx: &mut Ctx<'_, '_, Account>, (buffer, size): (Ptr, Ptr)) -> Result<Reply, End> {
    let (buffer, size) = near(buffer, size)?;
    let room = match ctx.read_or_raise::<u32>(size)? {
        Ok(room) => room,
        Err(reply) => return Ok(reply),
    };
    let fits = fits(room);
    if fits && let Err(reply) = ctx.write_or_raise(buffer, &USER_NAME)? {
        return Ok(reply);
    }
    let told = if fits { NAME_SIZE } else { SHORT_SIZE };
    if let Err(reply) = ctx.write_or_raise(size, &told.to_le_bytes())? {
        return Ok(reply);
    }
    if !fits {
        return ctx.fail(WinError::INSUFFICIENT_BUFFER, FALSE);
    }
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: 大きさを読み書きできないか、入れ物へ書けなければ access violation
/// - 後: 大きさへ終わりの 0 を含めた長さを書く。収まれば名前と 0 を書いて TRUE (最後のエラーは変えない)。収まらなければ、入る分の初めの文字を書いて ERROR_INSUFFICIENT_BUFFER で FALSE (大きさ 0 なら書かない) @test(sake::guests accounts::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 名前を書いた後で大きさを書けない
#[flux_rs::spec(fn(&mut Ctx<Account>, (Ptr, Ptr)) -> Result<Reply, End>)]
fn get_user_name_w(ctx: &mut Ctx<'_, '_, Account>, (buffer, size): (Ptr, Ptr)) -> Result<Reply, End> {
    let (buffer, size) = near(buffer, size)?;
    let room = match ctx.read_or_raise::<u32>(size)? {
        Ok(room) => room,
        Err(reply) => return Ok(reply),
    };
    let fits = fits(room);
    let written = sake_advapi32_core::account::user_name_wide(room);
    if let Err(reply) = ctx.write_or_raise(buffer, &written)? {
        return Ok(reply);
    }
    if let Err(reply) = ctx.write_or_raise(size, &NAME_SIZE.to_le_bytes())? {
        return Ok(reply);
    }
    if !fits {
        return ctx.fail(WinError::INSUFFICIENT_BUFFER, FALSE);
    }
    Ok(Reply::Return(TRUE))
}
