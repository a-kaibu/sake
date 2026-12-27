//! 利用者の名前 (advapi32 の `GetUserNameA`・`W`)。
//!
//! 利用者は shell32 の特別なフォルダー (`C:\Users\sake\...`) と同じ `sake`。

#[cfg(kani)]
mod proofs;

use sake_save::Save;
use sake::end::End;
use sake::guest::Ptr;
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

/// 名前を書く文字の幅。
#[derive(Clone, Copy)]
enum Text {
    Ansi,
    Wide,
}

/// 大きさを読み、名前を入れ物へ、長さを大きさの番地へ書く。
///
/// # 契約
/// - 拒む: 低い 4 GiB の外の番地は `Unsupported`、大きさを読み書きできないか、書く入れ物へ書けなければ access violation
/// - 後: A は収まれば名前と 0 を書いて長さ、収まらなければ入れ物に触れず要る長さの倍 ([`SHORT_SIZE`])。W は入る分の初めの文字を書いて、いつも終わりの 0 を含めた長さ。収まれば TRUE (最後のエラーは変えない)、収まらなければ ERROR_INSUFFICIENT_BUFFER で FALSE @test(sake::guests username::the_default_host_matches_windows) @test(sake::guests accounts::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 名前を書いた後で大きさを書けない
#[flux_rs::spec(fn(&mut Ctx<Account>, Ptr, Ptr, Text) -> Result<Reply, End>)]
fn get_user_name(ctx: &mut Ctx<'_, '_, Account>, buffer: Ptr, size: Ptr, text: Text) -> Result<Reply, End> {
    let (buffer, size) = buffer.near().zip(size.near()).ok_or_else(|| unsupported("GetUserName", Advapi32Case::UnreadableArgs))?;
    let room = match ctx.read_or_raise::<u32>(size)? {
        Ok(room) => room,
        Err(reply) => return Ok(reply),
    };
    let fits = fits(room);
    let (written, told) = match text {
        Text::Ansi if fits => (USER_NAME.to_vec(), NAME_SIZE),
        Text::Ansi => (Vec::new(), SHORT_SIZE),
        Text::Wide => (sake_advapi32_core::account::user_name_wide(room), NAME_SIZE),
    };
    if !written.is_empty()
        && let Err(reply) = ctx.write_or_raise(buffer, &written)?
    {
        return Ok(reply);
    }
    if let Err(reply) = ctx.write_or_raise(size, &told.to_le_bytes())? {
        return Ok(reply);
    }
    if !fits {
        return ctx.fail(WinError::INSUFFICIENT_BUFFER, FALSE);
    }
    Ok(Reply::Return(TRUE))
}

/// `GetUserNameA(lpBuffer, pcbBuffer)` ([`get_user_name`])。
#[flux_rs::spec(fn(&mut Ctx<Account>, (Ptr, Ptr)) -> Result<Reply, End>)]
fn get_user_name_a(ctx: &mut Ctx<'_, '_, Account>, (buffer, size): (Ptr, Ptr)) -> Result<Reply, End> {
    get_user_name(ctx, buffer, size, Text::Ansi)
}

/// `GetUserNameW(lpBuffer, pcbBuffer)` ([`get_user_name`])。
#[flux_rs::spec(fn(&mut Ctx<Account>, (Ptr, Ptr)) -> Result<Reply, End>)]
fn get_user_name_w(ctx: &mut Ctx<'_, '_, Account>, (buffer, size): (Ptr, Ptr)) -> Result<Reply, End> {
    get_user_name(ctx, buffer, size, Text::Wide)
}
