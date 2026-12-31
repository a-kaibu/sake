//! 装置の COM の物の IUnknown と、捨てること。

use sake::win::args::ComObject;
use super::pacer::{self, Turn};
use super::super::Winmm;
use sake::end::End;
use sake::guest::Va;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::S_OK;
use sake::win::{Reply, state};
use super::*;

/// IUnknown::QueryInterface。
///
/// # 契約
/// - 拒む: 音の終端のオブジェクトでないポインタ、読めないか測っていない IID、書けない出力先なら `End`
/// - 後: 答える IID なら [`Thing::face`] のポインタを書いて参照を増やし S_OK。答えなければ NULL を書いて E_NOINTERFACE。最後のエラーは変えない @test(sake::guests wasapidev::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn query_interface(ctx: &mut Ctx<'_, '_, Winmm>, (this, iid, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IMMDeviceEnumerator::QueryInterface";
    let (main, thing) = thing(ctx, API, this.0)?;
    let wanted = wanted(ctx, API, iid.get())?;
    let found = match thing.face(wanted) {
        Face::Main => main,
        Face::Second => second(ctx, main, thing)?,
        Face::Refused => return refuse(ctx, API, out.get(), E_NOINTERFACE),
    };
    on_table(API, ctx.dll_mut().audio.things.add(main))?;
    put(ctx, API, out.get(), &found.to_le_bytes())?;
    Ok(Reply::Return(S_OK))
}

/// IUnknown::AddRef。
///
/// # 契約
/// - 拒む: 音の終端のオブジェクトでないポインタなら `End`
/// - 後: 参照を一つ増やし、増やした後の数。最後のエラーは変えない @test(sake::guests wasapidev::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn add_ref(ctx: &mut Ctx<'_, '_, Winmm>, (this,): (ComObject,)) -> Result<Reply, End> {
    let (main, _) = thing(ctx, "IMMDeviceEnumerator::AddRef", this.0)?;
    Ok(Reply::Return(on_table("IMMDeviceEnumerator::AddRef", ctx.dll_mut().audio.things.add(main))?))
}

/// IUnknown::Release。
///
/// # 契約
/// - 拒む: 音の終端のオブジェクトでないポインタなら `End`
/// - 後: 参照を一つ減らして残りの数。0 になれば消し、持っていた参照も減らす。最後のエラーは変えない @test(sake::guests wasapidev::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn release(ctx: &mut Ctx<'_, '_, Winmm>, (this,): (ComObject,)) -> Result<Reply, End> {
    let (main, _) = thing(ctx, "IMMDeviceEnumerator::Release", this.0)?;
    let (refs, removed) = on_table("IMMDeviceEnumerator::Release", ctx.dll_mut().audio.things.release(main))?;
    let mut gone: Vec<(u32, Thing)> = removed.map(|thing| (main, thing)).into_iter().collect();
    while let Some((addr, thing)) = gone.pop() {
        forget(ctx, addr, thing)?;
        for held in thing.holds().into_iter().flatten() {
            gone.extend(on_table("IMMDeviceEnumerator::Release", ctx.dll_mut().audio.things.release(held))?.1.map(|thing| (held, thing)));
        }
    }
    Ok(Reply::Return(refs))
}

/// 参照の無くなったオブジェクト `thing` の、流れともう一つのポインタと区画を片付ける。
///
/// # 契約
/// - 前: `main` は表から外したばかりのオブジェクトの主なポインタ @caller
/// - 拒む: 区画を空けられなければ `End`
/// - 後: 区画が空きに戻る。クライアントなら流れを閉じ、出力の面ならクライアントがそれを忘れる @test(sake::guests wasapirender::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32, Thing) -> Result<(), End>)]
pub(super) fn forget(ctx: &mut Ctx<'_, '_, Winmm>, main: u32, thing: Thing) -> Result<(), End> {
    if matches!(thing, Thing::Client) {
        pacer::turn(ctx, main, Turn::Gone)?;
    }
    let (winmm, _, env) = ctx.parts();
    let audio = &mut winmm.audio;
    let mut lent = None;
    match thing {
        Thing::Enumerator => audio.enumerator = None,
        Thing::Render(client) => audio.streams.get_mut(&client).ok_or(state("出力の面のクライアントの流れが無い"))?.render = None,
        Thing::Client => {
            if let Some(mut stream) = audio.streams.remove(&main) {
                finish(&mut stream, env, main);
                lent = Some(Va::new(stream.base));
            }
        }
        Thing::Collection(_) | Thing::Device(_) | Thing::Store => {}
    }
    let second = second_of(&audio.seconds, main);
    if let Some(second) = second {
        audio.seconds.remove(&second);
        ctx.free_com_object(second)?;
    }
    if let Some(base) = lent {
        ctx.free_pages(base)?;
    }
    ctx.free_com_object(main)
}
