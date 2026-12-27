//! ゲストのメモリの、16 ビットの番地での読み書きと、16 ビットの番号と番地の引き方。

use kome::Resource;
use sake::end::End;
use sake::guest::Va;
use sake::win::cases::Win16Case;
use sake::win::ctx::Ctx;
use sake::win::env::abi::{self, Guest};
use sake::win::api::unsupported;
use sake::win::state;
use sake::win::win16::Win16;
use sake_win16::layout::{self, Field, Misfit};
use sake_win16::names::Names;
use sake_win16_core::stack::Write;
use sake_win16_core::system::{Seen, Task};

/// ゲストの指す所が無いときの、止まる理由。
///
/// # 契約
/// - 後: [`Win16Case::PointerOutside`] @test(sake::win16 what_is_not_listed_is_named)
pub(crate) fn outside() -> End {
    unsupported("LPSTR", Win16Case::PointerOutside)
}

/// 呼んだタスク。
#[flux_rs::spec(fn(&mut Ctx<Win16>) -> Result<&mut Task, End>)]
pub(crate) fn task<'c>(ctx: &'c mut Ctx<'_, '_, Win16>) -> Result<&'c mut Task, End> {
    let thread = ctx.thread();
    ctx.dll_mut().task(thread)
}

/// 構造体の幅を変える間、番号と番地の対応を引くもの。
#[flux_rs::spec(fn(&mut Ctx<Win16>) -> Result<Seen, End>)]
pub(crate) fn seen<'c>(ctx: &'c mut Ctx<'_, '_, Win16>) -> Result<Seen<'c>, End> {
    let image_base = ctx.core().image_base().get();
    Ok(Seen { system: ctx.dll_mut().running()?, image_base })
}

/// 引数の far の番地 `far` の、プロセスの番地。0 は 0 のまま。
///
/// # 契約
/// - 拒む: 指す所が無ければ [`outside`]
/// - 後: 0 か、プロセスの番地 @test(sake::win16 what_is_not_listed_is_named)
#[flux_rs::spec(fn(&mut Ctx<Win16>, u32) -> Result<u32, End>)]
pub(crate) fn far(ctx: &mut Ctx<'_, '_, Win16>, far: u32) -> Result<u32, End> {
    ctx.dll_mut().running()?.far(far).ok_or_else(outside)
}

/// far の番地 `far` の、プロセスの番地。0 も指す所が要る。
#[flux_rs::spec(fn(&mut Ctx<Win16>, u32) -> Result<Va, End>)]
pub(crate) fn linear(ctx: &mut Ctx<'_, '_, Win16>, far: u32) -> Result<Va, End> {
    ctx.dll_mut().running()?.linear(far).ok_or_else(outside)
}

/// 資源かクラスの名前 `name` の、32 ビットの形。上位が 0 なら番号。
#[flux_rs::spec(fn(&mut Ctx<Win16>, u32) -> Result<u32, End>)]
pub(crate) fn resource_name(ctx: &mut Ctx<'_, '_, Win16>, name: u32) -> Result<u32, End> {
    ctx.dll_mut().running()?.resource_name(name).ok_or_else(outside)
}

/// 引数の語 `value` のハンドルの、32 ビットの値。
#[flux_rs::spec(fn(&mut Ctx<Win16>, u32) -> Result<u32, End>)]
pub(crate) fn wide(ctx: &mut Ctx<'_, '_, Win16>, value: u32) -> Result<u32, End> {
    Ok(ctx.dll_mut().running()?.wide_handle(value))
}

/// 32 ビットのハンドル `value` の、16 ビットの番号。
///
/// # 契約
/// - 拒む: 16 ビットの番号が尽きたら `End`
/// - 後: 前に渡した番号か、新しい番号 @test(sake::win16gui released_dc_numbers_are_reused)
#[flux_rs::spec(fn(&mut Ctx<Win16>, u32) -> Result<u16, End>)]
pub(crate) fn narrow(ctx: &mut Ctx<'_, '_, Win16>, value: u32) -> Result<u16, End> {
    ctx.dll_mut().running()?.handles.narrow(value).ok_or(End::Limit(Resource::HostMemory))
}

/// モジュールの実体 `instance` の、32 ビットの関数に渡す値。0 は 0 のまま。
pub(crate) const fn instance_of(ctx: &Ctx<'_, '_, Win16>, instance: u32) -> u32 {
    if instance == 0 { 0 } else { ctx.core().image_base().get() }
}

/// 構造体の幅を変えられないときの、止まる理由。
///
/// # 契約
/// - 後: 番号が尽きたなら [`End::Limit`]、番地なら [`outside`] @test(sake::win16gui a_window_procedure_sees_narrow_messages)
pub(crate) fn refused(misfit: Misfit) -> End {
    match misfit {
        Misfit::Numbers => End::Limit(Resource::HostMemory),
        Misfit::Length => state("16 ビットの構造体の長さ"),
        Misfit::Pointer => outside(),
    }
}

/// `at` からの `len` バイト。
///
/// # 契約
/// - 拒む: 読めなければ [`outside`]、kome の失敗なら `End`
/// - 後: `at` から `len` バイト @test(sake::win16gui a_window_procedure_sees_narrow_messages)
#[flux_rs::spec(fn(&mut Ctx<Win16>, Va, usize) -> Result<Vec<u8>, End>)]
pub(crate) fn bytes(ctx: &mut Ctx<'_, '_, Win16>, at: Va, len: usize) -> Result<Vec<u8>, End> {
    let process = ctx.process();
    abi::read_vec(process, ctx.env(), at, len).or_fault()?.map_err(|_| outside())
}

/// `at` からの `N` バイト。
///
/// # 契約
/// - 拒む: 読めなければ [`outside`]、kome の失敗なら `End`
/// - 後: `at` から `N` バイト @test(sake::win16gui a_window_procedure_sees_narrow_messages)
#[flux_rs::spec(fn(&mut Ctx<Win16>, Va) -> Result<[u8; N], End>)]
pub(crate) fn array<const N: usize>(ctx: &mut Ctx<'_, '_, Win16>, at: Va) -> Result<[u8; N], End> {
    let process = ctx.process();
    let mut bytes = [0; N];
    abi::read_into(process, ctx.env(), at, &mut bytes).or_fault()?.map_err(|_| outside())?;
    Ok(bytes)
}

/// `at` へ `bytes` を書く。
#[flux_rs::spec(fn(&mut Ctx<Win16>, Va, &[u8]) -> Result<(), End>)]
pub(crate) fn put(ctx: &mut Ctx<'_, '_, Win16>, at: Va, bytes: &[u8]) -> Result<(), End> {
    let process = ctx.process();
    abi::write_bytes(process, ctx.env(), at, bytes).or_fault()?.map_err(|_| outside())
}

/// 並べた写し `writes` を書く。
#[flux_rs::spec(fn(&mut Ctx<Win16>, &[Write]) -> Result<(), End>)]
pub(crate) fn put_all(ctx: &mut Ctx<'_, '_, Win16>, writes: &[Write]) -> Result<(), End> {
    for write in writes {
        put(ctx, write.at, &write.bytes)?;
    }
    Ok(())
}

/// far の番地 `text` の、終わりの 0 を除いた文字列。
///
/// # 契約
/// - 拒む: 指す所が無いか、64 KiB の中で終わらなければ [`outside`]
/// - 後: 0 の前までのバイト @test(sake::win16 the_local_heap_keeps_its_bytes)
#[flux_rs::spec(fn(&mut Ctx<Win16>, u32) -> Result<Vec<u8>, End>)]
pub(crate) fn string16(ctx: &mut Ctx<'_, '_, Win16>, text: u32) -> Result<Vec<u8>, End> {
    let at = linear(ctx, text)?;
    string(ctx, at)
}

/// 番地 `at` の、終わりの 0 を除いた文字列。
///
/// # 契約
/// - 拒む: 読めないか、64 KiB の中で終わらなければ [`outside`]
/// - 後: 0 の前までのバイト @test(sake::win16gui a_window_procedure_sees_narrow_messages)
#[flux_rs::spec(fn(&mut Ctx<Win16>, Va) -> Result<Vec<u8>, End>)]
pub(crate) fn string(ctx: &mut Ctx<'_, '_, Win16>, at: Va) -> Result<Vec<u8>, End> {
    let process = ctx.process();
    abi::read_c_string(process, ctx.env(), at, 0x1_0000).or_fault()?.map_err(|_| outside())?.ok_or_else(outside)
}

/// far の番地 `from` の、`fields` の並びの構造体の、32 ビットの形。
///
/// # 契約
/// - 拒む: 読めないか、指す所の無い far ポインターがあれば `End`
/// - 後: 欄を広げた構造体 @test(sake::win16gui a_window_procedure_sees_narrow_messages)
#[flux_rs::spec(fn(&mut Ctx<Win16>, u32, &[Field]) -> Result<Vec<u8>, End>)]
pub(crate) fn widened_at(ctx: &mut Ctx<'_, '_, Win16>, from: u32, fields: &[Field]) -> Result<Vec<u8>, End> {
    let at = Va::new(far(ctx, from)?);
    let thin = bytes(ctx, at, layout::thin_len(fields))?;
    layout::widen(&seen(ctx)?, fields, &thin).map_err(refused)
}

/// far の番地 `to` へ、32 ビットの形の構造体 `wide` を 16 ビットの形で書く。`to` が 0 なら書かない。
///
/// # 契約
/// - 拒む: 書けないか、番号が尽きたら `End`
/// - 後: 欄を縮めた構造体を書く @test(sake::win16gui a_window_procedure_sees_narrow_messages)
#[flux_rs::spec(fn(&mut Ctx<Win16>, u32, &[Field], &[u8]) -> Result<(), End>)]
pub(crate) fn narrowed_to(ctx: &mut Ctx<'_, '_, Win16>, to: u32, fields: &[Field], wide: &[u8]) -> Result<(), End> {
    if to == 0 {
        return Ok(());
    }
    let thin = layout::narrow(&mut seen(ctx)?, fields, wide).map_err(refused)?;
    let at = Va::new(far(ctx, to)?);
    put(ctx, at, &thin)
}
