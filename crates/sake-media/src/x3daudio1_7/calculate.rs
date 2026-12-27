//! X3DAudioInitialize と X3DAudioCalculate の、ゲストの側。計算は [`sake_media_core::x3daudio`]。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::float::thread;
use sake_media_core::x3daudio::build::Build;
use sake_media_core::x3daudio::{Arguments, Memory, Setup, Stop};

use super::X3daudio;
use super::cases::X3daudioCase;

/// X3DAudio の関数の名前。
const NAME: &str = "X3DAudioCalculate";

/// ゲストのメモリに触れられない理由。
enum Fault {
    /// 実行を終える。
    End(End),
    /// 触れられない番地の例外。
    Raise(Reply),
}

/// 計算に貸すゲストのメモリ。
struct Guest<'c, 'w, 'e>(&'c mut Ctx<'w, 'e, X3daudio>);

impl Memory for Guest<'_, '_, '_> {
    type Fault = Fault;

    fn read<const N: usize>(&mut self, at: u32) -> Result<[u32; N], Fault> {
        self.0.read_or_raise(Va::new(at)).map_err(Fault::End)?.map_err(Fault::Raise)
    }

    fn write(&mut self, at: u32, word: u32) -> Result<(), Fault> {
        self.0.write_or_raise(Va::new(at), &word.to_le_bytes()).map_err(Fault::End)?.map_err(Fault::Raise)
    }
}

/// X3DAudioInitialize — ハンドルの 20 バイトを書く。
///
/// # 契約
/// - 拒む: スレッドの状態が無ければ `End`。引数かハンドルに触れられなければ access violation
/// - 後: ハンドルに五つの語 ([`Setup::handle`]) を書いた。答えは、x87 の作りはハンドルの番地、SSE2 の作りは 0 @test(sake::guests x3dplace::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<X3daudio>, Build) -> Result<Reply, End>)]
pub(crate) fn initialize(ctx: &mut Ctx<'_, '_, X3daudio>, build: Build) -> Result<Reply, End> {
    let [mask, speed, handle] = match ctx.stacked()? {
        Ok(words) => words,
        Err(reply) => return Ok(reply),
    };
    let words = Setup { mask, speed }.handle().map(u32::to_le_bytes);
    if let Err(reply) = ctx.write_or_raise(Va::new(handle), words.as_flattened())? {
        return Ok(reply);
    }
    Ok(Reply::Return(match build {
        Build::X87 => handle,
        Build::Sse2 => 0,
    }))
}

/// X3DAudioCalculate — 頼む欄を計算して、設定の構造体と、その行列と遅れの並びに書く。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外 ([`X3daudioCase::MaskedOff`]) か、三角関数の範囲の外の角 ([`X3daudioCase::HugeAngle`]) なら `End`。構造体か並びに触れられなければ access violation
/// - 後: 距離はいつも、他は頼まれた欄だけを書いた。計算で起きた例外の旗がスレッドに残る @test(sake::guests x3dplace::the_default_host_matches_windows) @test(sake::guests x3dscene::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 前の欄を書いた後で止まる
pub(crate) fn calculate(ctx: &mut Ctx<'_, '_, X3daudio>, build: Build) -> Result<Reply, End> {
    let [handle, listener, emitter, flags, settings] = match ctx.stacked()? {
        Ok(words) => words,
        Err(reply) => return Ok(reply),
    };
    let floats = thread::environment(ctx)?.ok_or(unsupported(NAME, X3daudioCase::MaskedOff))?;
    let asked = Arguments { handle, listener, emitter, flags, settings };
    let (done, seen) = sake_media_core::x3daudio::calculate(&mut Guest(ctx), build, floats, asked);
    thread::settle(ctx, seen)?;
    match done {
        Ok(()) => Ok(Reply::Return(0)),
        Err(Stop::Memory(Fault::End(end))) => Err(end),
        Err(Stop::Memory(Fault::Raise(reply))) => Ok(reply),
        Err(Stop::Angle(_)) => Err(unsupported(NAME, X3daudioCase::HugeAngle)),
    }
}
