//! WIC の画像を呼び返しながら読み取る手順。

use sake_geom::Point;
use sake_d2d1_core::places::Table;
use sake_d2d1_core::Refused;
use sake_d2d1_core::wic::{Named, Source};
use sake_vector::image::Image;
use crate::d2d1::D2d1;
use crate::d2d1::bitmap::Bitmap;
use crate::d2d1::cases::D2d1Case;
use crate::d2d1::factory::refused;
use crate::d2d1::object::Thing;
use crate::d2d1::target::keep;
use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::abi::{self, Guest as _};
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::state;
use super::{ADD_REF, API, BITMAP_PROBE, COPY_PIXELS, Finish, GET_DATA_POINTER, GET_SIZE, GET_STRIDE, Job, LOCK, LOCK_READ, Lent, Made, PROBES, Probe, QUERY_INTERFACE, RELEASE, Step, asked};

/// HRESULT が失敗か。
const fn failed(result: u32) -> bool {
    result & 0x8000_0000 != 0
}

/// `job` を、源の答えた失敗 `result` で終える。
///
/// # 契約
/// - 拒む: 出力先が NULL なら `End`
/// - 後: 出力先に NULL を書いて `result` @test(sake::guests d2dwic::the_default_host_matches_windows)
/// - 失敗: 変えない ctx
#[flux_rs::spec(fn(&mut Ctx<D2d1>, Job, u32) -> Result<Reply, End>)]
fn failure(ctx: &mut Ctx<'_, '_, D2d1>, job: Job, result: u32) -> Result<Reply, End> {
    crate::d2d1::factory::refuse(ctx, API, Va::new(job.out), result)
}

/// [`PROBES`] の `at` 番目を呼ぶ。呼び終えていれば大きさを聞く。
///
/// # 契約
/// - 拒む: [`asked`] の拒むもの
/// - 後: 次の呼び出し @test(sake::guests d2dwic::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 表を読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, Job, Made, (u32, u32)) -> Result<Reply, End>)]
fn probe(ctx: &mut Ctx<'_, '_, D2d1>, job: Job, made: Made, (at, bitmap): (u32, u32)) -> Result<Reply, End> {
    let step = Step::Probed { job, made, at, bitmap };
    match usize::try_from(at).ok().and_then(|at| PROBES.get(at)) {
        Some(Probe::Add) => asked(ctx, job.source, ADD_REF, Vec::new(), step),
        Some(Probe::Release) => asked(ctx, job.source, RELEASE, Vec::new(), step),
        Some(Probe::Query(iid)) => asked(ctx, job.source, QUERY_INTERFACE, vec![Arg::Block(iid.to_vec()), Arg::Block(vec![0; 4])], step),
        None => asked(ctx, job.source, GET_SIZE, vec![Arg::Block(vec![0; 4]), Arg::Block(vec![0; 4])], Step::Sized { job, made, bitmap }),
    }
}

/// [`PROBES`] の `at` 番目の答えを受けて、次を呼ぶ。
///
/// # 契約
/// - 拒む: 源が IWICBitmap でない面を答えれば `End`
/// - 後: IWICBitmap の答えを覚えて次の呼び出し @test(sake::guests d2dwic::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 表を読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, Job, Made, (u32, u32), (u32, &[Vec<u8>])) -> Result<Reply, End>)]
fn probed(ctx: &mut Ctx<'_, '_, D2d1>, job: Job, made: Made, (at, bitmap): (u32, u32), (result, contents): (u32, &[Vec<u8>])) -> Result<Reply, End> {
    let query = usize::try_from(at).ok().and_then(|at| PROBES.get(at)).is_some_and(|probe| matches!(probe, Probe::Query(_)));
    let answered = if query && !failed(result) { word(contents.get(1))? } else { 0 };
    if answered != 0 && at != BITMAP_PROBE {
        return Err(unsupported(API, D2d1Case::UnmeasuredSource));
    }
    probe(ctx, job, made, (at.saturating_add(1), if at == BITMAP_PROBE { answered } else { bitmap }))
}

/// 源が `bytes` の先頭に書いた語。
fn word(bytes: Option<&Vec<u8>>) -> Result<u32, End> {
    bytes.and_then(|bytes| bytes.first_chunk()).map(|word| u32::from_le_bytes(*word)).ok_or(state("WIC の源に渡した場所"))
}

/// 矩形 (WICRect) の 0 から `width` x `height`。
fn whole([width, height]: [u32; 2]) -> Vec<u8> {
    [0, 0, width, height].iter().flat_map(|word: &u32| word.to_le_bytes()).collect()
}

/// 源の方法が戻った後の続き。
///
/// # 契約
/// - 拒む: 測っていない源の答えなら `End`
/// - 後: 次の呼び出しか、作ったビットマップ @test(sake::guests d2dwic::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, Step, u32, &[Vec<u8>]) -> Result<Reply, End>)]
pub(in crate::d2d1) fn returned(ctx: &mut Ctx<'_, '_, D2d1>, step: Step, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
    match step {
        Step::Format(job) => {
            if failed(result) {
                return failure(ctx, job, result);
            }
            let guid: &[u8; 16] = contents.first().and_then(|bytes| bytes.first_chunk()).ok_or(state("GetPixelFormat に渡した場所"))?;
            let [format, alpha] = job.asked;
            let made = Source::of(guid).ok_or(Refused::PixelFormat).and_then(|kind| kind.bitmap(Named { format, alpha }).map(|format| Made { kind, format }));
            match made {
                Ok(made) => probe(ctx, job, made, (0, 0)),
                Err(why) => refused(ctx, API, Va::new(job.out), why),
            }
        }
        Step::Probed { job, made, at, bitmap } => probed(ctx, job, made, (at, bitmap), (result, contents)),
        Step::Sized { job, made, bitmap } => {
            if failed(result) {
                return failure(ctx, job, result);
            }
            let pixels = [word(contents.first())?, word(contents.get(1))?];
            let (stride, size) = match made.kind.lines(pixels.into()) {
                Ok(lines) => lines,
                Err(why) => return refused(ctx, API, Va::new(job.out), why),
            };
            if bitmap != 0 {
                let lent = Lent { job, made, pixels, bitmap, lock: 0 };
                let args = vec![Arg::Block(whole(pixels)), Arg::Value(LOCK_READ), Arg::Block(vec![0; 4])];
                return asked(ctx, bitmap, LOCK, args, Step::Locked(lent));
            }
            let Some(block) = ctx.heap_alloc_zeroed(size.max(1))? else {
                return refused(ctx, API, Va::new(job.out), Refused::Memory);
            };
            let args = vec![Arg::Block(whole(pixels)), Arg::Value(stride), Arg::Value(size), Arg::Value(block)];
            asked(ctx, job.source, COPY_PIXELS, args, Step::Copied { job, made, pixels, stride, block })
        }
        Step::Copied { job, made, pixels, stride, block } => {
            let answer = copied(ctx, job, made, (pixels, stride, block), result);
            ctx.heap_return(block, "WIC の写し先")?;
            answer
        }
        Step::Locked(lent) => {
            if failed(result) {
                return dropped(ctx, lent, Finish::Fail(result));
            }
            let lent = Lent { lock: word(contents.get(1))?, ..lent };
            let args = vec![Arg::Block(vec![0; 4]), Arg::Block(vec![0; 4])];
            asked(ctx, lent.lock, GET_DATA_POINTER, args, Step::Pointed(lent))
        }
        Step::Pointed(lent) => {
            if failed(result) {
                return dropped(ctx, lent, Finish::Fail(result));
            }
            let data = word(contents.get(1))?;
            asked(ctx, lent.lock, GET_STRIDE, vec![Arg::Block(vec![0; 4])], Step::Strided { lent, data })
        }
        Step::Strided { lent, data } => {
            if failed(result) {
                return dropped(ctx, lent, Finish::Fail(result));
            }
            let stride = word(contents.first())?;
            match image_from(ctx, lent.made, (lent.pixels, stride, data))? {
                Ok(image) => dropped(ctx, lent, Finish::Build(image)),
                Err(raised) => Ok(raised),
            }
        }
        Step::Dropped { job, lock: 0, then } | Step::Unlocked { job, then } => finished(ctx, job, then),
        Step::Dropped { job, lock, then } => asked(ctx, lock, RELEASE, Vec::new(), Step::Unlocked { job, then }),
    }
}

/// 源の答えた IWICBitmap を返す。
///
/// # 契約
/// - 拒む: [`asked`] の拒むもの
/// - 後: Release の呼び出し @test(sake::guests d2dwic::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 表を読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, Lent, Finish) -> Result<Reply, End>)]
fn dropped(ctx: &mut Ctx<'_, '_, D2d1>, lent: Lent, then: Finish) -> Result<Reply, End> {
    asked(ctx, lent.bitmap, RELEASE, Vec::new(), Step::Dropped { job: lent.job, lock: lent.lock, then })
}

/// ロックを返した後で、答えを出す。
///
/// # 契約
/// - 拒む: 出力先が NULL なら `End`
/// - 後: 失敗を答えるか、ビットマップを作って S_OK @test(sake::guests d2dwic::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, Job, Finish) -> Result<Reply, End>)]
fn finished(ctx: &mut Ctx<'_, '_, D2d1>, job: Job, then: Finish) -> Result<Reply, End> {
    match then {
        Finish::Fail(result) => failure(ctx, job, result),
        Finish::Build(image) => keep(ctx, API, job.target, Thing::Bitmap(Bitmap { options: job.options, ..Bitmap::plain(image, job.dots) }), Va::new(job.out)),
    }
}

/// 一行 `stride` バイトで番地 `data` から並ぶ画素の、大きさ `pixels` の絵。
///
/// # 契約
/// - 拒む: 画素を持てない大きさなら `End`
/// - 後: 読めれば絵、触れられなければ access violation の答え @test(sake::guests d2dwic::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, Made, ([u32; _], u32, u32)) -> Result<Result<Image, Reply>, End>)]
fn image_from(ctx: &mut Ctx<'_, '_, D2d1>, made: Made, (pixels, stride, data): ([u32; 2], u32, u32)) -> Result<Result<Image, Reply>, End> {
    let [width, height] = pixels;
    let mut image = Image::new(pixels, made.format).ok_or(unsupported(API, D2d1Case::HugeImage))?;
    let (row_bytes, _) = made.kind.lines([width, 1].into()).map_err(|_| unsupported(API, D2d1Case::HugeImage))?;
    let mut line = vec![0; host_len(row_bytes)];
    for row in 0..height {
        let (process, at) = (ctx.process(), ctx.at());
        if let Err(raised) = abi::read_into(process, ctx.env(), Va::new(Table { base: data, stride }.at(row)), &mut line).or_raise(at)? {
            return Ok(Err(raised));
        }
        image.put_row(Point { x: 0, y: row }, &line);
    }
    Ok(Ok(image))
}

/// 写し先のブロックに源の書いた画素で、ビットマップを作る。
///
/// # 契約
/// - 拒む: 画素を持てない大きさなら `End`
/// - 後: 写しの失敗はその答え、幅が 0 なら E_INVALIDARG で NULL を書き、他はビットマップを作って S_OK @test(sake::guests d2dwic::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, Job, Made, ([u32; _], u32, u32), u32) -> Result<Reply, End>)]
fn copied(ctx: &mut Ctx<'_, '_, D2d1>, job: Job, made: Made, (pixels, stride, block): ([u32; 2], u32, u32), result: u32) -> Result<Reply, End> {
    if failed(result) {
        return failure(ctx, job, result);
    }
    if pixels[0] == 0 {
        return refused(ctx, API, Va::new(job.out), Refused::Argument);
    }
    match image_from(ctx, made, (pixels, stride, block))? {
        Ok(image) => finished(ctx, job, Finish::Build(image)),
        Err(raised) => Ok(raised),
    }
}
