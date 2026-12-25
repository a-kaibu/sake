//! userenv の `GetUserProfileDirectoryW`。rg.exe は `USERPROFILE` が無いときに利用者のフォルダーをこれで調べる。
//!
//! 利用者は shell32 の特別なフォルダー (`C:\Users\sake\...`) と同じ `sake`。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, FALSE, TRUE, api, unsupported};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::handles::{Handle, Object};
use sake_save::Save;

pub mod cases;

use cases::UserenvCase;

/// userenv の状態 (プロセスごと)。持つものは無い。
#[derive(Debug, Default, Save)]
pub struct Userenv;

sake::win::leaf::leaf!(Userenv, Userenv);

/// この DLL の関数の表。
static TABLES: &[&[Api]] = &[&APIS];

static APIS: [Api; 1] = [api!(Userenv, "GetUserProfileDirectoryW", get_user_profile_directory_w)];

impl sake::win::ctx::SetsLastError for Userenv {}

/// 利用者のフォルダー。
const PROFILE: &str = r"C:\Users\sake";
/// [`PROFILE`] の文字数 (終わりの 0 を含む)。
const NEEDED: u32 = 14;
const _: () = assert!(PROFILE.len() + 1 == 14, "長さは NEEDED");

/// 今のプロセスのトークンと、今のスレッドが使うトークンの疑似ハンドル。
const OWN_TOKENS: [u32; 2] = [0xFFFF_FFFC, 0xFFFF_FFFA];
/// トークンの中身を読む権利 (TOKEN_QUERY)。
const TOKEN_QUERY: u32 = 8;

/// 長さ `room` 文字の入れ物 (`absent` なら NULL) へ書く文字数 (終わりの 0 を含む)。[`NEEDED`] に足りなければ、入るだけを書いて
/// 終わりに 0 を置く (Windows 実機 guest/userenv.golden の short)。
///
/// # 契約
/// - 後: 入れ物が無いか長さが 0 なら 0、そうでなければ長さと [`NEEDED`] の小さい方 @test(sake::guests userenv::the_default_host_matches_windows)
///
/// 篩型で絞らない: 長さはどの値でも (比べるだけ)
const fn copied(absent: bool, room: u32) -> u32 {
    if absent { 0 } else if room < NEEDED { room } else { NEEDED }
}

fn own_token(ctx: &Ctx<'_, '_, Userenv>, token: u32) -> bool {
    OWN_TOKENS.contains(&token) || matches!(ctx.core().handles.get(Handle(token)), Some(Object::Token(access)) if access & TOKEN_QUERY != 0)
}

/// 長さを読み、名前を入るだけ書き、長さへ要る長さを書く。
///
/// # 契約
/// - 拒む: 長さを読み書きできないか、名前を書けなければ access violation
/// - 後: 名前を [`copied`] の文字数だけ書き、長さへ要る長さを書く。全て入れば最後のエラーを 0 にして TRUE、足りなければ ERROR_INSUFFICIENT_BUFFER で FALSE @test(sake::guests userenv::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を書いた後で長さを書けない
fn tell(ctx: &mut Ctx<'_, '_, Userenv>, buffer: Va, size: Va) -> Result<Reply, End> {
    let room = match ctx.read_or_raise::<u32>(size)? {
        Ok(room) => room,
        Err(reply) => return Ok(reply),
    };
    let copied = copied(buffer.get() == 0, room);
    if copied > 0 {
        let kept = PROFILE.encode_utf16().take(sake::guest::host_len(copied.saturating_sub(1)));
        let wide: Vec<u8> = kept.chain([0]).flat_map(u16::to_le_bytes).collect();
        if let Err(reply) = ctx.write_or_raise(buffer, &wide)? {
            return Ok(reply);
        }
    }
    if let Err(reply) = ctx.write_or_raise(size, &NEEDED.to_le_bytes())? {
        return Ok(reply);
    }
    if copied == NEEDED {
        return ctx.fail(WinError::SUCCESS, TRUE);
    }
    ctx.fail(WinError::INSUFFICIENT_BUFFER, FALSE)
}

/// `GetUserProfileDirectoryW(トークン, 入れ物, 長さ)`。
///
/// # 契約
/// - 拒む: 自分のプロセスの、中身を読めるトークンでないか、長さや入れ物を読み書きできなければ `End` か access violation
/// - 後: 長さが NULL なら ERROR_INVALID_PARAMETER。入れば名前と終わりの 0 を書き、長さへ要る長さを書き、最後のエラーを 0 にして TRUE。入らなければ入るだけを書き、長さへ要る長さを書いて ERROR_INSUFFICIENT_BUFFER @test(sake::guests userenv::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を書いた後で長さを書けない
fn get_user_profile_directory_w(ctx: &mut Ctx<'_, '_, Userenv>, (token, buffer, size): (Handle, Va, Va)) -> Result<Reply, End> {
    const API: &str = "GetUserProfileDirectoryW";
    if !own_token(ctx, token.0) {
        return Err(unsupported(API, UserenvCase::OtherToken));
    }
    if size.get() == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    tell(ctx, buffer, size)
}

#[cfg(test)]
mod tests {
    use super::{NEEDED, copied};
    use proptest::prelude::*;

    proptest! {
        #[test]
        fn a_name_is_copied_as_far_as_the_room_reaches(absent: bool, room: u32) {
            let copied = copied(absent, room);
            prop_assert!(copied <= room && copied <= NEEDED);
            prop_assert_eq!(copied == NEEDED, !absent && room >= NEEDED);
            prop_assert_eq!(copied == 0, absent || room == 0);
        }
    }
}
