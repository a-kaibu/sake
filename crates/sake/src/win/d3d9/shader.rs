//! 頂点とピクセルのシェーダー (IDirect3DVertexShader9・IDirect3DPixelShader9) を作ることと、作った語の読み戻し。
//!
//! 実機 (guest/d3d9make.golden) では、作れる列は、検査 ([`super::validator`]) が誤りを一つも報告せずに終える列のうち、装置の持つ
//! 定数の外を読まないもの。
//! だから作るときも検査と同じ規則 ([`super::code`]) に語を順に渡す。

use super::code::{Program, Stage, Step, Version, operands, version};
use super::device::give;
use super::image::{get_words, put_words};
use super::object::{Kind, give_child};
use super::{D3D_OK, D3d9, INVALIDCALL};
use crate::end::End;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::cases::D3d9Case;
use crate::win::ctx::Ctx;

/// 終わりの語。
const END: u32 = 0xFFFF;
/// 一つのシェーダーの語の数の限り。規則の許す命令とコメントの長さの限りより多い。
const MOST: usize = 0x1_0000;

/// 作ったシェーダー。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Shader {
    /// 装置のオブジェクト。
    pub(super) device: u32,
    /// 頂点かピクセルか。
    pub(super) stage: Stage,
    /// 版の語から終わりの語までの、渡された語。
    pub(super) words: Vec<u32>,
}

/// 番地 `from` の、種類 `stage` のシェーダーの語の列。決まりに合わなければ `None`。
///
/// # 契約
/// - 拒む: 読めないか、規則も誤りも測っていない語なら `api` の `End`
/// - 後: 版の語から終わりの語まで検査の規則に合えば全ての語。種類が違うか、誤りがあるか、装置に無い定数を読めば `None` @test(sake::guests d3d9make::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (読めなければ止まる)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, Stage, u32) -> Result<Option<Vec<u32>>, End>)]
fn read(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, stage: Stage, from: u32) -> Result<Option<Vec<u32>>, End> {
    let unmeasured = || unsupported(api, D3d9Case::ShaderCode);
    let mut at = from;
    let mut next = |ctx: &mut Ctx<'_, '_, D3d9>| {
        let [word] = get_words(ctx, api, at)?;
        at = at.checked_add(4).ok_or(unsupported(api, D3d9Case::UnreadableArgs))?;
        Ok::<u32, End>(word)
    };
    let first = next(ctx)?;
    if Stage::from_word(first) != Some(stage) {
        return Ok(None);
    }
    let Some(Version::Known(model)) = version(first) else { return Err(unmeasured()) };
    let mut program = Program::new(model);
    let mut words = vec![first];
    let mut sound = true;
    while words.len() < MOST {
        let head = next(ctx)?;
        let start = words.len();
        words.push(head);
        let step = if head == END {
            program.finish()
        } else {
            for _ in 0..operands(model, head).ok_or_else(unmeasured)? {
                words.push(next(ctx)?);
            }
            program.instruction(words.get(start..).ok_or_else(unmeasured)?)
        };
        match step {
            Step::Unmeasured => return Err(unmeasured()),
            Step::Stop(_) => return Ok(None),
            Step::Go(faults) => sound = sound && faults.is_empty(),
        }
        if head == END {
            return Ok((sound && !program.beyond_device()).then_some(words));
        }
    }
    Err(unmeasured())
}

/// IDirect3DDevice9::CreateVertexShader。
///
/// # 契約
/// - 拒む: 装置でない、読めないか規則を測っていない語の列、書けない出力先、尽きた資源なら `End`
/// - 後: 語の列が検査の規則に合えば参照 1 の新しい IDirect3DVertexShader9 で、装置の参照を一つ持つ。合わなければ何も書かずに INVALIDCALL。最後のエラーは変えない @test(sake::guests d3d9make::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — オブジェクトを作った後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn create_vertex_shader(ctx: &mut Ctx<'_, '_, D3d9>, (this, function, out): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::CreateVertexShader";
    ctx.dll().device(API, this)?;
    match read(ctx, API, Stage::Vertex, function)? {
        Some(words) => give_child(ctx, API, this, Kind::Shader(Shader { device: this, stage: Stage::Vertex, words }), out),
        None => Ok(Reply::Return(INVALIDCALL)),
    }
}

/// IDirect3DDevice9::CreatePixelShader。
///
/// # 契約
/// - 拒む: 装置でない、読めないか規則を測っていない語の列、書けない出力先、尽きた資源なら `End`
/// - 後: 語の列が検査の規則に合えば参照 1 の新しい IDirect3DPixelShader9 で、装置の参照を一つ持つ。合わなければ NULL を書いて INVALIDCALL。最後のエラーは変えない @test(sake::guests d3d9make::the_default_host_matches_windows) @test(sake::guests d3d9shade::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — オブジェクトを作った後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn create_pixel_shader(ctx: &mut Ctx<'_, '_, D3d9>, (this, function, out): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::CreatePixelShader";
    ctx.dll().device(API, this)?;
    if let Some(words) = read(ctx, API, Stage::Pixel, function)? {
        return give_child(ctx, API, this, Kind::Shader(Shader { device: this, stage: Stage::Pixel, words }), out);
    }
    put_words(ctx, API, out, &[0])?;
    Ok(Reply::Return(INVALIDCALL))
}

/// IDirect3DVertexShader9 と IDirect3DPixelShader9 の GetDevice。
///
/// # 契約
/// - 拒む: シェーダーでないか、書けない出力先なら `End`
/// - 後: 作った装置を書き、その参照が一つ増える @test(sake::guests d3d9make::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_device(ctx: &mut Ctx<'_, '_, D3d9>, (this, out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DVertexShader9::GetDevice";
    let device = ctx.dll().shader(API, this)?.device;
    give(ctx, API, device, out)
}

/// IDirect3DVertexShader9 と IDirect3DPixelShader9 の GetFunction。
///
/// # 契約
/// - 拒む: シェーダーでないか、書けない出力先なら `End`
/// - 後: `size` に語の全てのバイト数を書いて D3D_OK。`out` が NULL でなければ、`size` の元の値を見ずに、作ったときの語をコメントも含めて全て書く @test(sake::guests d3d9make::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_function(ctx: &mut Ctx<'_, '_, D3d9>, (this, out, size): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DVertexShader9::GetFunction";
    let words = ctx.dll().shader(API, this)?.words.clone();
    if out != 0 {
        put_words(ctx, API, out, &words)?;
    }
    let bytes = u32::try_from(words.len()).ok().and_then(|count| count.checked_mul(4)).ok_or(unsupported(API, D3d9Case::ShaderCode))?;
    put_words(ctx, API, size, &[bytes])?;
    Ok(Reply::Return(D3D_OK))
}
