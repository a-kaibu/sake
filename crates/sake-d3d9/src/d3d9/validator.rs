//! シェーダーの検査の窓口 (Direct3DShaderValidatorCreate9 の IDirect3DShaderValidator9)。D3DX は組み立てたシェーダーを
//! 一命令ずつここへ渡し、誤りを報告の関数で受け取る。
//!
//! 段階と答えは [`sake_d3d9_core::d3d9::validator`]。

use sake_num::host_len;
use sake_d3d9_core::d3d9::sizes::dword_bytes;
use sake::win::series::{self, OnZero};
use sake::win::args::{ComObject, DataLength, Flags, Number, Param};
use sake_d3d9_core::d3d9::validator::{Answer, Origin, Report, Reporter, Validator};
use super::object::{Kind, new_object};
use super::D3d9;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, api, unsupported};
use sake::win::callback::Arg;
use crate::d3d9::cases::D3d9Case;
use sake::win::ctx::Ctx;

/// 読む命令の語の数の限り (コメントの長さの限りと、その語)。
const MOST_WORDS: u32 = 0x8000;

/// 検査の関数。
pub static APIS: [Api; 1] = [
    api!(D3d9, "Direct3DShaderValidatorCreate9", create_validator),
];

/// 答え `value` を返す。報告 `reports` があれば先に報告の関数を順に呼ぶ。
///
/// # 契約
/// - 後: 報告ごとに (名前、行、旗、番号、文、値) を渡す呼び返しの後で `value`、無いか報告の関数が NULL なら `value` @test(sake::guests d3d9rule::the_default_host_matches_windows)
fn answer(validator: &Validator, reports: Vec<Report>, value: u32) -> Reply {
    if validator.report() == 0 {
        return Reply::Return(value);
    }
    let calls = reports.into_iter().map(|report| {
        let mut text = report.text.into_bytes();
        text.push(0);
        vec![Arg::Value(report.place.file), Arg::Value(report.place.line), Arg::Value(report.flags), Arg::Value(report.id), Arg::Block(text), Arg::Value(validator.context())]
    });
    series::each(Va::new(validator.report()), calls.collect(), OnZero::Continue, value)
}

/// Direct3DShaderValidatorCreate9。
///
/// # 契約
/// - 拒む: 尽きた資源なら `End`
/// - 後: 参照 1 の新しい IDirect3DShaderValidator9 @test(sake::guests d3d9perf::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — COM の区画を足す途中で資源が尽きて止まる
#[flux_rs::spec(fn(&mut Ctx<D3d9>, ()) -> Result<Reply, End>)]
fn create_validator(ctx: &mut Ctx<'_, '_, D3d9>, (): ()) -> Result<Reply, End> {
    let kind = Kind::Validator(Box::new(Validator::new()));
    Ok(Reply::Return(new_object(ctx, 1, kind)?))
}

/// 検査の一段 `step` を行って答える。
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32, F) -> Result<Reply, End>)]
fn step<F: FnOnce(&mut Validator) -> Option<Answer>>(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, this: u32, step: F) -> Result<Reply, End> {
    let validator = ctx.dll_mut().validator_mut(api, this)?;
    let (reports, value) = step(validator).ok_or(unsupported(api, D3d9Case::ShaderRule))?;
    Ok(answer(validator, reports, value))
}

/// IDirect3DShaderValidator9::Begin。旗 (最後の引数) は答えを変えない。
///
/// # 契約
/// - 拒む: IDirect3DShaderValidator9 でないか、シェーダーの途中なら `End`
/// - 後: 報告の関数と値を覚えて [`Validator::begin`] の答え @test(sake::guests d3d9perf::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 報告の関数を覚えた後で止まる
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Va, Param, Flags)) -> Result<Reply, End>)]
pub(super) fn begin(ctx: &mut Ctx<'_, '_, D3d9>, (this, report, context, _flags): (ComObject, Va, Param, Flags)) -> Result<Reply, End> {
    step(ctx, "IDirect3DShaderValidator9::Begin", this.0, |validator| {
        validator.report_to(Reporter { report: report.get(), context: context.0 });
        validator.begin()
    })
}

/// IDirect3DShaderValidator9::Instruction。
///
/// # 契約
/// - 拒む: IDirect3DShaderValidator9 でない、読めない語、規則も誤りも測っていない命令なら `End`
/// - 後: [`Validator::instruction`] の答え @test(sake::guests d3d9perf::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 命令を覚えた後で止まる
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Va, Number, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn instruction(ctx: &mut Ctx<'_, '_, D3d9>, (this, file, line, from, count): (ComObject, Va, Number, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "IDirect3DShaderValidator9::Instruction";
    let count = count.0.min(MOST_WORDS);
    let bytes = abi::read_vec(ctx.process(), ctx.env(), from, host_len(dword_bytes(count))).or_unsupported(API, D3d9Case::UnreadableArgs)?;
    let words: Vec<u32> = bytes.as_chunks::<4>().0.iter().map(|chunk| u32::from_le_bytes(*chunk)).collect();
    step(ctx, API, this.0, |validator| validator.instruction(Origin { file: file.get(), line: line.0 }, &words))
}

/// IDirect3DShaderValidator9::End。
///
/// # 契約
/// - 拒む: IDirect3DShaderValidator9 でないか、測っていない終わり方なら `End`
/// - 後: [`Validator::end`] の答え @test(sake::guests d3d9perf::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`step`] と同じ
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn end(ctx: &mut Ctx<'_, '_, D3d9>, (this,): (ComObject,)) -> Result<Reply, End> {
    step(ctx, "IDirect3DShaderValidator9::End", this.0, Validator::end)
}
