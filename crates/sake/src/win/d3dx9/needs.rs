//! d3dx9 が他の DLL とプロセス全体に頼むこと。d3dx9 の処理の関数が自分の状態 ([`super::D3dx9`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ (規則 ctx-needs)。

use sake_cpu::f80::{Exceptions, F80};
use sake_cpu::sse::Mxcsr;

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::cases::D3dx9Case;
use crate::win::ctx::Ctx;
use crate::win::d3dcompiler::blob;
use crate::win::state;

use super::math::float::{Floats, Raised};
use super::D3dx9;

/// `bytes` を中身にした参照 1 の ID3DXBuffer (ID3DBlob と同じオブジェクト) を作り、出力先 `out` (NULL なら作らない) へ書く。
///
/// # 契約
/// - 拒む: 区画かヒープのブロックを取れなければ `Limit`。出力先に書けなければ access violation
/// - 後: `out` が NULL でなければ、`bytes` を持つ新しい ID3DXBuffer のポインタを書いた @test(sake::guests asmps10::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, Va, &[u8]) -> Result<Result<(), Reply>, End>)]
pub(super) fn put_buffer(ctx: &mut Ctx<'_, '_, D3dx9>, out: Va, bytes: &[u8]) -> Result<Result<(), Reply>, End> {
    if out.get() == 0 {
        return Ok(Ok(()));
    }
    let at = ctx.at();
    let (win, env) = ctx.whole();
    blob::put(&mut Ctx::new(win, env, at), out, bytes)
}

/// 呼んだスレッドの CPU の状態。
///
/// # 契約
/// - 拒む: スレッドの状態が無ければ `End`
/// - 後: 呼んだスレッドの x86 の状態
/// - 変える: ctx
/// - 失敗: 何も変えない
fn cpu<'a>(ctx: &'a mut Ctx<'_, '_, D3dx9>) -> Result<&'a mut sake_cpu::Cpu, End> {
    let thread = ctx.thread();
    let (_, core, _) = ctx.parts();
    Ok(&mut core.threads.get_mut(&thread).ok_or(state("d3dx9 を呼んだスレッドの状態が無い"))?.cpu)
}

/// 呼んだスレッドの浮動小数点の計算の環境 (MXCSR の丸め方と x87 の制御語)。
///
/// # 契約
/// - 拒む: どちらかの例外を隠していなければ `End` ([`D3dx9Case::UnmaskedFloats`])
/// - 後: スレッドの丸め方と精度の、例外の起きていない環境 @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
pub(super) fn floats(ctx: &mut Ctx<'_, '_, D3dx9>, api: &'static str) -> Result<Floats, End> {
    let cpu = cpu(ctx)?;
    let mxcsr = Mxcsr::from_bits(cpu.sse.mxcsr_bits());
    let every = Exceptions::from_bits(u16::MAX);
    if mxcsr.masked() != every || Exceptions::from_bits(cpu.fpu.control()) != every {
        return Err(unsupported(api, D3dx9Case::UnmaskedFloats));
    }
    Ok(Floats::new(mxcsr.mode(), cpu.fpu.control()))
}

/// 呼んだスレッドの xmm5 と xmm6 の上の二つの欄 (単精度のビット)。
///
/// # 契約
/// - 拒む: スレッドの状態が無ければ `End`
/// - 後: 欄の順に、xmm5 の二つと xmm6 の二つ @test(sake::guests dxnear::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 欄はどの値でも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>) -> Result<[u32; 4], End>)]
pub(super) fn upper_lanes(ctx: &mut Ctx<'_, '_, D3dx9>) -> Result<[u32; 4], End> {
    let [.., fifth, sixth, _] = cpu(ctx)?.sse.xmm;
    let upper = |register: u128| {
        let [_, _, _, _, _, _, _, _, a, b, c, d, e, f, g, h] = register.to_le_bytes();
        [u32::from_le_bytes([a, b, c, d]), u32::from_le_bytes([e, f, g, h])]
    };
    let ([a, b], [c, d]) = (upper(fifth), upper(sixth));
    Ok([a, b, c, d])
}

/// 計算で起きた例外の旗を、呼んだスレッドの MXCSR と x87 の状態語に足す。
///
/// # 契約
/// - 拒む: スレッドの状態が無ければ `End`
/// - 後: 起きた例外の旗が立ち、立っていた旗はそのまま。空の登録を降ろした回数だけ、積み重ねの頭が進む @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
pub(super) fn settle(ctx: &mut Ctx<'_, '_, D3dx9>, raised: Raised) -> Result<(), End> {
    let cpu = cpu(ctx)?;
    let (sse, x87) = raised.registers();
    let mut mxcsr = Mxcsr::from_bits(cpu.sse.mxcsr_bits());
    mxcsr.raise_flags(sse);
    cpu.sse.set_mxcsr_bits(mxcsr.bits());
    cpu.fpu.set_status_bits(x87, x87);
    for _ in 0..raised.popped() {
        cpu.fpu.pop();
    }
    Ok(())
}

/// 単精度の値 `bits` を、呼んだスレッドの x87 の登録に積む (float を返す関数の答え)。
///
/// # 契約
/// - 拒む: 積む先が空きでなければ `End`
/// - 後: ST(0) が `bits` の値 @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ビットはどの値でも (登録の値に全て収まる)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, u32) -> Result<(), End>)]
pub(super) fn push_single(ctx: &mut Ctx<'_, '_, D3dx9>, bits: u32) -> Result<(), End> {
    let fpu = &mut cpu(ctx)?.fpu;
    if !fpu.room() {
        return Err(state("float を返す x87 の登録に空きが無い"));
    }
    fpu.push(F80::from_f32_bits(bits).value);
    Ok(())
}
