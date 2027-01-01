//! USER の TABBEDTEXTOUT: タブ位置の 16 ビットの整数の並びを 32 ビットに広げて TabbedTextOutA を呼ぶ。

use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::win16::Win16;
use sake_win16_core::records::int;
use sake_win16_core::stack::Arg;
use sake_win16_core::system::AfterFlat;
use sake::win::api::Dll::User32;

use crate::gate::{Call16, Flat, Reply16};
use crate::guest;

/// 引数は (DC、x、y、文字、長さ、タブ位置の数、タブ位置の far、タブの原点)。数が 0 かタブ位置が NULL なら並びは渡さない。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読めない番地か、kome の失敗なら `End`
/// - 後: 広げた引数の TabbedTextOutA の答え (高さと幅) を DX:AX で返す @test(sake::win16icon a_sixteen_bit_program_writes_tabbed_text)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Call16) -> Result<Reply16, End>)]
pub(super) fn tabbed_text_out(ctx: &mut Ctx<'_, '_, Win16>, call: &Call16) -> Result<Reply16, End> {
    let [hdc, x, y, text, count, number, stops, origin] = call.args[..] else { return Err(state("引数の数")) };
    let (count, number) = (int(count), int(number));
    let stops = match sake_win16_core::tabs::length(number) {
        Some(length) if stops != 0 => {
            let at = guest::linear(ctx, stops)?;
            Arg::Bytes(sake_win16_core::tabs::widened(&guest::bytes(ctx, at, length)?))
        }
        _ => Arg::Value(0),
    };
    let values = [guest::wide(ctx, hdc)?, int(x), int(y), guest::far(ctx, text)?, count, number];
    let mut args: Vec<Arg> = values.into_iter().map(Arg::Value).collect();
    args.extend([stops, Arg::Value(int(origin))]);
    Ok(Reply16::Flat(Flat { dll: User32, name: "TabbedTextOutA", args, back: AfterFlat::Plain, keep: Vec::new() }))
}
