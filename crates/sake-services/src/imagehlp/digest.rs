//! imagehlp の ImageGetDigestStream。
//!
//! Windows 実機 (guest/imagedigest.golden から imagedigest6.golden) で測った。呼ぶバイト列は [`sake_imagehlp_core::digest`]。
//! ファイルの全体を読んでから、バイト列を一つずつゲストのヒープに置いて関数を呼ぶ。ファイルの位置は動かさない。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, FALSE, TRUE, api, unsupported};
use sake::win::args::{Flags, Handle};
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::leaf::{Continues, call};
use sake::win::state;
use sake_imagehlp_core::digest::{Refused, plan};
use sake_save::Save;

use super::certificate;
use super::Imagehlp;
use super::cases::ImagehlpCase;

const API: &str = "ImageGetDigestStream";

/// 署名の対象を呼ぶ関数。
pub static APIS: [Api; 1] = [api!(Imagehlp, "ImageGetDigestStream", portable digest_stream)];

/// 呼び終えていないバイト列。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Feeding {
    /// 呼ぶ関数。
    #[save(1)]
    sink: u32,
    /// 関数へ渡す DIGEST_HANDLE。
    #[save(2)]
    handle: u32,
    /// 残りのバイト列 (後ろから呼ぶ)。
    #[save(3)]
    rest: Vec<Vec<u8>>,
    /// 最後まで並べられたか。
    #[save(4)]
    complete: bool,
    /// 呼んでいるバイト列のブロック。
    #[save(5)]
    block: u32,
}

/// `ImageGetDigestStream(ファイル, 指定, 関数, DIGEST_HANDLE)`。
///
/// # 契約
/// - 拒む: [`certificate::start`] の拒むもの
/// - 後: 関数が NULL かファイルが使えなければ ERROR_INVALID_PARAMETER。他は署名の対象を順に関数へ渡す @test(sake::guests imagedigest::the_default_host_matches_windows)
fn digest_stream(ctx: &mut Ctx<'_, '_, Imagehlp>, (file, level, sink, handle): (Handle, Flags, Va, Va)) -> Result<Reply, End> {
    if sink.get() == 0 {
        return certificate::refused(ctx);
    }
    certificate::start_digest(ctx, file, level.0, sink.get(), handle.get())
}

/// ファイルの全体 `bytes` の署名の対象を呼び始める。
///
/// # 契約
/// - 拒む: 節の位置が回り込む像と、節の表がオプションの見出しに重なる像は `Unsupported`
/// - 後: 像でなければ ERROR_INVALID_PARAMETER。他は初めのバイト列を呼ぶ @test(sake::guests imagedigest3::the_default_host_matches_windows)
pub(super) fn begin(ctx: &mut Ctx<'_, '_, Imagehlp>, bytes: &[u8], level: u32, sink: u32, handle: u32) -> Result<Reply, End> {
    let planned = match plan(bytes, level) {
        Ok(planned) => planned,
        Err(Refused::Image) => return certificate::refused(ctx),
        Err(Refused::Wraps) => return Err(unsupported(API, ImagehlpCase::DigestWraps)),
        Err(Refused::Overlapped) => return Err(unsupported(API, ImagehlpCase::DigestOverlapped)),
    };
    let mut rest = planned.chunks;
    rest.reverse();
    feed(ctx, Feeding { sink, handle, rest, complete: planned.complete, block: 0 })
}

/// 次のバイト列を呼ぶ。無ければ答える。
fn feed(ctx: &mut Ctx<'_, '_, Imagehlp>, mut feeding: Feeding) -> Result<Reply, End> {
    let Some(chunk) = feeding.rest.pop() else {
        return if feeding.complete { ctx.fail(WinError::SUCCESS, TRUE) } else { certificate::refused(ctx) };
    };
    let length = u32::try_from(chunk.len()).map_err(|_| unsupported(API, ImagehlpCase::HugeCertificateFile))?;
    feeding.block = ctx.heap_alloc(length)?.ok_or(unsupported(API, ImagehlpCase::DigestHeapExhausted))?;
    if let Err(raised) = ctx.write_or_raise(Va::new(feeding.block), &chunk)? {
        return Ok(raised);
    }
    let args = vec![Arg::Value(feeding.handle), Arg::Value(feeding.block), Arg::Value(length)];
    Ok(call(ctx, feeding.sink, args, &feeding))
}

impl Continues for Imagehlp {
    /// # 契約
    /// - 拒む: 呼んでいる間にブロックが放されていれば `End`
    /// - 後: 関数が 0 を返せば ERROR_OPERATION_ABORTED、他は次のバイト列を呼ぶ @test(sake::guests imagedigest::the_default_host_matches_windows)
    fn returned(ctx: &mut Ctx<'_, '_, Self>, next: Feeding, result: u32, _: &[Vec<u8>]) -> Result<Reply, End> {
        if !ctx.heap_free(next.block) {
            return Err(state("署名の対象のブロックが放されている"));
        }
        if result == 0 {
            return ctx.fail(WinError::OPERATION_ABORTED, FALSE);
        }
        feed(ctx, next)
    }
}
