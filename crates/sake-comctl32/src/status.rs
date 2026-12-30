//! 状態の帯の頼みの運び方。`CreateStatusWindowW` と手続きの扱いは [`sake_comctl32_core::status::calls`] が持つ。

use core::fmt::Debug;

use sake::end::End;
use sake::win::Reply;
use sake::win::api::{Api, Dll, api, unsupported};
use sake::win::callback::{Arg, Callback};
use sake::win::ctx::Ctx;
use sake::win::kernel32::codepage;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_comctl32_core::status::calls::{Bars, CreateStatusWindow, Facts, Function, Parent, Request, Told};
use sake_comctl32_core::status::paint::{Draw, Shade};
use sake_gdi32::look::{Op, Smoothing};
use sake_gdi32::surface::{Area, Rgb};
use sake_gdi32::{Gdi, Hgdi};
use sake_save::Save;
use sake_user32::syscolor::system_color;
use sake_user32::{Family, User};
use sake_winapi::guest::Guest;

use crate::cases::Comctl32Case;
use crate::{Comctl32, needs};

pub(crate) use sake_comctl32_core::status::extent;

const API: &str = "StatusProc";
/// 版 6 の区切りの線と、つまみの点の色。
const SEPARATOR: Rgb = Rgb { red: 0xD7, green: 0xD7, blue: 0xD7 };
const DOT: Rgb = Rgb { red: 0xBF, green: 0xBF, blue: 0xBF };

/// comctl32 の状態の帯の関数。
pub(crate) static APIS: [Api; 1] = [api!(Comctl32, "CreateStatusWindowW", narrow step(bars) CreateStatusWindow)];

/// 手続きの借りるもの。
pub(crate) fn bars<'a>(ctx: &'a mut Ctx<'_, '_, Comctl32>) -> Bars<'a> {
    let process = ctx.process();
    let (own, _, _, env) = ctx.layers();
    Bars { guest: Guest::new(env, process), bars: &mut own.statuses }
}

/// ウィンドウ `hwnd` の様子。
fn facts(ctx: &Ctx<'_, '_, Comctl32>, hwnd: u32) -> Option<Facts> {
    let user = &ctx.under().user;
    let window = user.window(hwnd)?;
    let parent = match window.family {
        Family::Child { parent, .. } => user.window(parent.0).map(|found| Parent { hwnd: parent, style: found.style, client: found.client() }),
        Family::Top | Family::Owned { .. } => None,
    };
    Some(Facts { window: window.window, client: window.client(), parent })
}

/// 色の番号の色。
fn color(shade: Shade) -> Rgb {
    match shade {
        Shade::Face => system_color(15),
        Shade::Highlight => system_color(20),
        Shade::Shadow => system_color(16),
        Shade::Separator => SEPARATOR,
        Shade::Dot => DOT,
    }
}

/// DC の論理の矩形の、描く面の矩形。
///
/// # 契約
/// - 拒む: [`sake_gdi32::look::device`] の拒むもの
/// - 後: [`sake_gdi32::look::device`] と同じ @test(sake::guests statuspaint::the_default_host_matches_windows)
fn area(ctx: &mut Ctx<'_, '_, Comctl32>, dc: u32, rect: sake_geom::Rect<i32>) -> Result<Area, End> {
    sake_gdi32::look::device(&ctx.on::<Gdi>(), API, dc, [rect.left, rect.top, rect.right, rect.bottom])
}

/// DC `dc` に `draws` を描く。`font` があれば描く間だけ DC に選ぶ。
///
/// # 契約
/// - 拒む: コードページに無い文字、DC でないハンドルなら `End`
/// - 後: 帯を DC に描く。DC に選んでいる書体は変えない @test(sake::guests statuspaint::the_default_host_matches_windows) @test(sake::guests statusshow::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 前のものを描いた後で止まる
fn draw(ctx: &mut Ctx<'_, '_, Comctl32>, dc: u32, font: Option<u32>, draws: Vec<Draw>, texts: &[Vec<u16>]) -> Result<(), End> {
    let refuse = || unsupported(API, Comctl32Case::StatusMessage);
    let before = match font {
        Some(font) => Some(ctx.on::<Gdi>().dll_mut().lend_font(Hgdi(dc), font).ok_or_else(refuse)?),
        None => None,
    };
    for draw in draws {
        let ops = match draw {
            Draw::Fill(rect, shade) => vec![Op::Fill(area(ctx, dc, rect)?, color(shade))],
            Draw::Text { part, at, within } => {
                let units = texts.get(part).ok_or_else(refuse)?;
                let text = codepage::ansi(units, ctx.core().code_page).ok_or_else(refuse)?;
                let start = area(ctx, dc, sake_geom::Rect { left: at.x, top: at.y, right: at.x, bottom: at.y })?;
                vec![Op::Within(area(ctx, dc, within)?), Op::Text((start.left, start.top), text, system_color(18), Smoothing::Font)]
            }
        };
        sake_gdi32::look::draw(&mut ctx.on::<Gdi>(), API, dc, &ops)?;
    }
    if let Some(before) = before {
        ctx.on::<Gdi>().dll_mut().restore_font(Hgdi(dc), before);
    }
    Ok(())
}

/// user32 の関数の名前。
const fn name(function: Function) -> &'static str {
    match function {
        Function::CreateWindow => "CreateWindowExW",
        Function::DefaultProcedure => "DefWindowProcW",
        Function::Send => "SendMessageW",
        Function::SetPos => "SetWindowPos",
        Function::Invalidate => "InvalidateRect",
        Function::BeginPaint => "BeginPaint",
        Function::EndPaint => "EndPaint",
    }
}

impl Carry<Comctl32> for Request {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Comctl32>, keep: Keep<N>) -> Result<Carried<Told, N>, End> {
        let reply = match self {
            Self::Facts(hwnd) => Told::Facts(facts(ctx, hwnd.0)),
            Self::Version6 => Told::Version6(needs::is_version6(ctx)?),
            Self::Atom => Told::Value(u32::from(sake_user32::controls::status_atom(&mut ctx.on::<User>())?)),
            Self::CreateFont => Told::Value(sake_user32::controls::create(&mut ctx.on::<User>())?.0),
            Self::Metrics(font) => {
                let (tall, leading) = sake_user32::controls::tall_and_leading(&mut ctx.on::<User>(), API, Hgdi(font))?;
                Told::Metrics { tall, leading }
            }
            Self::Height(font) => {
                let (_, tall) = sake_user32::controls::size(&mut ctx.on::<User>(), API, Hgdi(font), b"")?;
                Told::Value(tall.cast_unsigned())
            }
            Self::DeleteFont(font) => {
                sake_user32::controls::delete(&mut ctx.on::<User>(), Hgdi(font));
                Told::Done
            }
            Self::Call(function, args) => {
                let target = ctx.whole().0.api_gate(Dll::User32, name(function))?;
                let args = args.into_iter().map(Arg::Value).collect();
                return Ok(Carried::Later(Reply::Call(Callback { target, args, then: keep.then() })));
            }
            Self::Allocate(bytes) => Told::Block(ctx.heap_alloc(bytes)?),
            Self::Release(block) => Told::Freed(ctx.heap_free(block)),
            Self::Draw { dc, font, draws, texts } => {
                draw(ctx, dc, font, draws, &texts)?;
                Told::Done
            }
        };
        Ok(Carried::Now(reply, keep))
    }

    fn received(arrived: Arrived<'_>) -> Result<Told, End> {
        needs::returned(arrived).map(Told::Value)
    }
}
