//! ゲストのメモリの項目の文字の読み書き ([`super`])。一覧は UTF-16 で持つ。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::kernel32::codepage::{self, cp932::Invalid};
use sake_user32_core::listview::rows::fitted;

use super::API;
use crate::cases::User32Case;
use crate::inherited::text_at;
use crate::{Encoding, User};

/// `addr` の NUL で終わる文字を、`encoding` の呼び方で読んで UTF-16 にする。
///
/// # 契約
/// - 拒む: NULL か、長すぎる文字なら `End`
/// - 後: A は既定の ANSI コードページから変えた単位。読めなければ access violation の答え @test(sake::guests listwide::the_default_host_matches_windows)
pub(super) fn read(ctx: &mut Ctx<'_, '_, User>, addr: u32, encoding: Encoding) -> Result<Result<Vec<u16>, Reply>, End> {
    const LIMIT: usize = 0x7FFF;
    match encoding {
        Encoding::Ansi => {
            let bytes = match text_at(ctx, API, addr)? {
                Ok(bytes) => bytes,
                Err(reply) => return Ok(Err(reply)),
            };
            let units = codepage::widen(&bytes, ctx.core().code_page, Invalid::Replace).ok_or(sake::win::state("置き換える変換の失敗"))?;
            Ok(Ok(units))
        }
        Encoding::Wide if addr == 0 => Err(unsupported(API, User32Case::UnmeasuredNull)),
        Encoding::Wide => {
            let at = ctx.at();
            match abi::read_wide(ctx.core().process, ctx.env(), Va::new(addr), LIMIT).or_raise(at)? {
                Ok(Some(units)) => Ok(Ok(units.units().to_vec())),
                Ok(None) => Err(unsupported(API, User32Case::ControlTextTooLong)),
                Err(reply) => Ok(Err(reply)),
            }
        }
    }
}

/// `text` を `encoding` の形で `room` 単位の入れ物 `buffer` に写し、写した長さ (NUL の前の単位の数) を返す。
///
/// # 契約
/// - 拒む: 入れ物の大きさが 0 か、A で既定の ANSI コードページにできない文字か、書けない入れ物なら `End`
/// - 後: 入る分の文字と NUL @test(sake::guests listwide::the_default_host_matches_windows)
pub(super) fn write(ctx: &mut Ctx<'_, '_, User>, text: &[u16], buffer: u32, room: u32, encoding: Encoding) -> Result<u32, End> {
    let room = sake::guest::host_len(room);
    let (bytes, length) = match encoding {
        Encoding::Ansi => {
            let ansi = codepage::ansi(text, ctx.core().code_page).ok_or(unsupported(API, User32Case::TitleNotAnsi))?;
            let bytes = fitted(&ansi, room).ok_or(unsupported(API, User32Case::ListItemForm))?;
            let length = bytes.iter().take_while(|&&byte| byte != 0).count();
            (bytes, length)
        }
        Encoding::Wide => {
            let units = fitted(text, room).ok_or(unsupported(API, User32Case::ListItemForm))?;
            let length = units.iter().take_while(|&&unit| unit != 0).count();
            (units.iter().flat_map(|unit| unit.to_le_bytes()).collect(), length)
        }
    };
    abi::write_bytes(ctx.core().process, ctx.env(), Va::new(buffer), &bytes).or_unsupported(API, User32Case::UnreadableWritableMemory)?;
    u32::try_from(length).map_err(|_| sake::win::state("文字の長さが 32 ビットを超えた"))
}
