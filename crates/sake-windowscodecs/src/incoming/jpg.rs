//! ゲームの流れの JPEG の画素の写し。
//!
//! 流れを読む順は [`sake_windowscodecs_core::incoming::scan`] が決め、ここは行が解読できるまで流れを呼んで、解読できた行を写す。
//! 絵は読んだ中身から作り直すので保存しない。

use std::rc::Rc;

use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::S_OK;
use sake::win::state;
use sake_image::{Picture, Rect, Shrink, Size};
use sake_windowscodecs_core::incoming::Answer;
use sake_windowscodecs_core::incoming::scan::{Band, Pulled, Stream};

use super::pulled;

use super::copy::{Copying, asked, placed};
use crate::Windowscodecs;
use crate::cases::WindowscodecsCase;
use crate::objects::Halt;
use crate::frame;

/// 呼ばれた関数。
const API: &str = "IWICBitmapSource::CopyPixels";

/// `this` の絵のデコーダーの、JPEG の読み具合。
///
/// # 契約
/// - 拒む: 読み具合を持たない古い保存のデコーダーは `ForeignStream`
/// - 後: 読み具合を貸す @test(sake::guests wicstreamjpg::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
pub(super) fn stream_of<'c>(ctx: &'c mut Ctx<'_, '_, Windowscodecs>, this: u32) -> Result<&'c mut Stream, Halt> {
    Ok(frame::settle(ctx, API, this)?.scan.as_mut().ok_or(unsupported(API, WindowscodecsCase::ForeignStream))?)
}

/// `this` の絵の写しに要る所まで読み始める。
///
/// # 契約
/// - 拒む: 読む順を測っていない作りは `UnmeasuredFile`
/// - 後: 流れの呼び出しか、画素を書いた答え @test(sake::guests wicstreamjpg::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 流れを呼んだ後で断る
///
/// 篩型で絞らない: 写しはどれでも
pub(super) fn started(ctx: &mut Ctx<'_, '_, Windowscodecs>, ticket: u32, copying: Copying) -> Result<Reply, Halt> {
    let band = Band::of(copying.rect());
    let stream = stream_of(ctx, copying.this)?;
    stream.scaled(Shrink::Whole);
    let pulled = stream.begin(band);
    pursued(ctx, ticket, copying, pulled)
}

/// 流れの方法の答え `answer` を受けて、続きを読むか、行を書く。
///
/// # 契約
/// - 拒む: 読む順を測っていない答えは `UnmeasuredFile`
/// - 後: 流れの呼び出しか、行を置き場へ書いた答え (失敗なら解読できた行まで) @test(sake::guests wicstreamjpg::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 流れを呼んだ後で断る
///
/// 篩型で絞らない: 答えはどの値でも (流れの答えはゲームが決める)
pub(super) fn returned(ctx: &mut Ctx<'_, '_, Windowscodecs>, ticket: u32, copying: Copying, answer: &Answer) -> Result<Reply, Halt> {
    let pulled = stream_of(ctx, copying.this)?.step(answer);
    pursued(ctx, ticket, copying, pulled)
}

/// 次にすること `pulled` をする。
///
/// # 契約
/// - 拒む: `Unmeasured` は `UnmeasuredFile`
/// - 後: 流れの呼び出しか、行を置き場へ書いた答え @test(sake::guests wicstreamjpg::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 流れを呼んだ後で断る
///
/// 篩型で絞らない: 状態はどれでも
fn pursued(ctx: &mut Ctx<'_, '_, Windowscodecs>, ticket: u32, copying: Copying, pulled: Pulled) -> Result<Reply, Halt> {
    if copying.pull.is_some() {
        return pulled::pursued(ctx, ticket, copying, pulled);
    }
    let below = Band::of(copying.rect()).bottom;
    let (result, end) = match pulled {
        Pulled::Ask(ask) => return asked(ctx, ticket, copying, ask),
        Pulled::Ready => (S_OK, below),
        Pulled::Failed { result, ready } => (result, ready.min(below)),
        Pulled::Unmeasured => return Err(unsupported(API, WindowscodecsCase::UnmeasuredFile).into()),
    };
    written(ctx, &copying, end)?;
    Ok(Reply::Return(result))
}

/// 写しの上の端から `end` の手前の行までを置き場へ書く。
///
/// # 契約
/// - 拒む: 読んだ中身から絵が作れなければ `UnmeasuredFile`
/// - 後: 解読できた行の画素 @test(sake::guests wicstreamjpg::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 行を書く途中で止まる
///
/// 篩型で絞らない: 行はどれでも
fn written(ctx: &mut Ctx<'_, '_, Windowscodecs>, copying: &Copying, end: u32) -> Result<(), Halt> {
    let count = Band { top: copying.y, bottom: end }.height();
    if count == 0 {
        return Ok(());
    }
    let picture = decoded(stream_of(ctx, copying.this)?, Shrink::Whole)?;
    if picture.size.height < end {
        return Err(state("JPEG の行の数").into());
    }
    let rect = Rect { x: copying.x, y: copying.y, size: Size { width: copying.width, height: count } };
    placed(ctx, copying, &picture, rect)
}

/// 読んだ中身を割合 `shrink` で解読した絵。中身が増えるまで同じ絵を使う (割合を変えれば [`Stream::scaled`] が捨てる)。
///
/// # 契約
/// - 拒む: 読んだ中身から絵が作れなければ `UnmeasuredFile`
/// - 後: 解読した絵 @test(sake::guests wicstreamjpg::the_default_host_matches_windows) @test(sake::guests wicstjs::the_default_host_matches_windows)
/// - 変える: stream
///
/// 篩型で絞らない: 中身はどのバイト列でも
pub(super) fn decoded(stream: &mut Stream, shrink: Shrink) -> Result<Rc<Picture>, Halt> {
    let length = stream.bytes().len();
    if let Some((made, picture)) = &stream.picture
        && *made == length
    {
        return Ok(Rc::clone(picture));
    }
    let picture = Rc::new(sake_image::shrunk(stream.bytes(), shrink).map_err(|_| unsupported(API, WindowscodecsCase::UnmeasuredFile))?);
    stream.picture = Some((length, Rc::clone(&picture)));
    Ok(picture)
}
