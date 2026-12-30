//! USER の wsprintf。

use sake::end::End;
use sake::guest::Va;
use sake::win::api::Dll::User32;
use sake::win::api::unsupported;
use sake::win::cases::Win16Case;
use sake::win::ctx::Ctx;
use sake::win::win16::Win16;
use sake_user32_core::printf::{Argument, arguments};
use sake_win16_core::records::{self, int};
use sake_win16_core::stack::Arg;
use sake_win16_core::system::AfterFlat;

use crate::gate::{Call16, Flat, Reply16};
use crate::guest;

/// 引数の幅だけを変えて、並びを受け取る 32 ビットの関数に書かせる。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読み書きできない番地か、後の Windows の書式か、kome の失敗なら `End`
/// - 後: 引数の幅を広げて wvsprintfA に書かせ、書いた文字の数を返す @test(sake::win16 strings_are_copied_and_formatted)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Call16) -> Result<Reply16, End>)]
pub(super) fn wsprintf(ctx: &mut Ctx<'_, '_, Win16>, call: &Call16) -> Result<Reply16, End> {
    let mut rest = Rest(call.rest);
    let (to, format) = (rest.long(ctx)?, rest.long(ctx)?);
    let template = guest::string16(ctx, format)?;
    let mut wide = Vec::new();
    for argument in arguments(&template).ok_or(unsupported("wsprintf", Win16Case::LaterFormat))? {
        wide.push(match argument {
            Argument::Signed => int(rest.word(ctx)?),
            Argument::Unsigned => rest.word(ctx)?,
            Argument::Long => rest.long(ctx)?,
            Argument::Text => {
                let text = rest.long(ctx)?;
                guest::far(ctx, text)?
            }
        });
    }
    let args = vec![Arg::Value(guest::far(ctx, to)?), Arg::Value(guest::far(ctx, format)?), Arg::Bytes(records::bytes(&wide))];
    Ok(Reply16::Flat(Flat { dll: User32, name: "wvsprintfA", args, back: AfterFlat::Plain, keep: Vec::new() }))
}

/// 可変個の引数の、まだ読んでいない所。
struct Rest(Va);

impl Rest {
    /// 次の語。
    #[flux_rs::spec(fn(&mut Self, &mut Ctx<Win16>) -> Result<u32, End>)]
    fn word(&mut self, ctx: &mut Ctx<'_, '_, Win16>) -> Result<u32, End> {
        let value = u16::from_le_bytes(guest::array(ctx, self.0)?);
        self.0 = self.0.wrapping_add(2);
        Ok(u32::from(value))
    }

    /// 次の二語。
    #[flux_rs::spec(fn(&mut Self, &mut Ctx<Win16>) -> Result<u32, End>)]
    fn long(&mut self, ctx: &mut Ctx<'_, '_, Win16>) -> Result<u32, End> {
        let value = u32::from_le_bytes(guest::array(ctx, self.0)?);
        self.0 = self.0.wrapping_add(4);
        Ok(value)
    }
}
