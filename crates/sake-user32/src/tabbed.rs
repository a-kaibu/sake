//! TabbedTextOutA。タブの位置と描く順の計算は [`sake_user32_core::tabbed`]。

use core::fmt::Debug;

use sake::end::End;
use sake::win::api::{Api, unsupported};
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake::win::kernel32::codepage;
use sake_gdi32::Hgdi;
use sake_gdi32::look::{Segment, segment_out};
use sake_save::Save;
use sake_winapi::guest::Guest;
use sake_user32_core::tabbed::calls::{Measured, Reply, Request, TabbedTextOut, Tabbing};

use super::User;
use super::needs;
use crate::cases::User32Case;

/// 関数の名前。
const API: &str = "TabbedTextOutA";
/// 平均の幅を決める 52 の英字。
const LETTERS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";

/// タブのある文字を描く関数。
pub static APIS: [Api; 1] = [row!(User32, "TabbedTextOutA", step(view) TabbedTextOut)];

/// TabbedTextOut の借りる状態。
fn view<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Tabbing<'a> {
    let process = ctx.process();
    let (_, _, _, env) = ctx.layers();
    Tabbing { guest: Guest::new(env, process) }
}

/// バイト `bytes` の幅の和。
fn width_of(ctx: &Ctx<'_, '_, User>, dc: u32, bytes: &[u8]) -> Result<i32, End> {
    let refused = || unsupported(API, User32Case::UnmeasuredTabbedText);
    let units = codepage::wide(bytes, ctx.core().code_page).ok_or_else(refused)?;
    let widths = units.into_iter().map(|unit| needs::text_letter(ctx, API, dc, unit)).collect::<Result<Vec<_>, End>>()?;
    sake_user32_core::tabbed::total(&widths).ok_or_else(refused)
}

/// DC `dc` の状態と、区切り `segments` の幅。
fn measured(ctx: &Ctx<'_, '_, User>, dc: u32, segments: &[Vec<u8>]) -> Result<Measured, End> {
    let refused = || unsupported(API, User32Case::UnmeasuredTabbedText);
    let (height, _) = needs::text_cell(ctx, API, dc)?;
    let (opaque, align) = ctx.under().text_mode(Hgdi(dc)).ok_or_else(refused)?;
    let average = sake_user32_core::tabbed::average(width_of(ctx, dc, LETTERS)?).ok_or_else(refused)?;
    let widths = segments.iter().map(|bytes| width_of(ctx, dc, bytes)).collect::<Result<Vec<_>, End>>()?;
    Ok(Measured { height, average, widths, opaque, align })
}

/// DC `dc` に区切りを順に描く。描く間の TA_* の印は `during`、描いた後は `after`。
fn draw(ctx: &mut Ctx<'_, '_, User>, dc: u32, pieces: Vec<Segment>, (during, after): (u32, u32)) -> Result<(), End> {
    ctx.under_mut().set_text_mode(Hgdi(dc), during);
    for piece in pieces {
        segment_out(&mut ctx.on::<sake_gdi32::Gdi>(), API, dc, piece)?;
    }
    ctx.under_mut().set_text_mode(Hgdi(dc), after);
    needs::text_measured(ctx)
}

impl Carry<User> for Request {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, User>, keep: Keep<N>) -> Result<Carried<Reply, N>, End> {
        let reply = match self {
            Request::Measure { dc, segments } => Reply::Measured(measured(ctx, dc, &segments)?),
            Request::Draw { dc, pieces, during, after } => {
                draw(ctx, dc, pieces, (during, after))?;
                Reply::Drawn
            }
        };
        Ok(Carried::Now(reply, keep))
    }

    fn received(_: Arrived<'_>) -> Result<Reply, End> {
        Err(state("その場で済むタブのある文字の頼みに、済んだ知らせが届いた"))
    }
}
