//! WIC の絵の源から作るビットマップ (ID2D1RenderTarget::CreateBitmapFromWicBitmap)。
//!
//! 全て Windows 実機 (guest/d2dwic.golden) で測った。
//! - 源の方法は、実機の順にゲストを呼ぶ。答えを待つ間の残りは続き ([`Step`]) に持つので、どこで保存しても続きから動く。
//! - 記述の点の数の誤りは源を呼ぶ前に、形式の誤りは GetPixelFormat の後に答える。源の解像度は尋ねない。
//! - GetPixelFormat の後、参照を二つ増やし、インターフェイスを二つ尋ねて参照を返し、IWICBitmap ともう一つを尋ねてから、大きさを聞く。
//! - 源が IWICBitmap を答えれば CopyPixels を呼ばず、Lock した画素を写す (GetDataPointer、GetStride、IWICBitmap の Release、ロックの Release の順)。

use sake_d2d1_core::Refused;
use sake_d2d1_core::wic::Source;
use sake_save::Save;
use sake_vector::form::Format;
use sake_vector::image::Image;
use sake_vector::real::Real;

use super::D2d1;
use super::bitmap::Bitmap;
use super::cases::D2d1Case;
use super::factory::{DPI, reals, refused};
use super::needs;
use super::object::{Thing, given};
use super::target::{keep, target};
use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::abi::{self, Guest};
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::ComObject;
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::guid;
use sake::win::state;

/// 方法の名前。
const API: &str = "ID2D1RenderTarget::CreateBitmapFromWicBitmap";

/// IUnknown と IWICBitmapSource の仮想関数の表の番号。
const QUERY_INTERFACE: u32 = 0;
/// AddRef。
const ADD_REF: u32 = 1;
/// Release。
const RELEASE: u32 = 2;
/// GetSize。
const GET_SIZE: u32 = 3;
/// GetPixelFormat。
const GET_PIXEL_FORMAT: u32 = 4;
/// CopyPixels。
const COPY_PIXELS: u32 = 7;
/// IWICBitmap::Lock。
const LOCK: u32 = 8;
/// IWICBitmapLock::GetStride。
const GET_STRIDE: u32 = 4;
/// IWICBitmapLock::GetDataPointer。
const GET_DATA_POINTER: u32 = 5;
/// Lock の読むための旗 (WICBitmapLockRead)。
const LOCK_READ: u32 = 2;
/// [`PROBES`] の IWICBitmap を尋ねる番号。
const BITMAP_PROBE: u32 = 6;

/// 形式を聞いてから大きさを聞くまでの呼び出し。
#[derive(Clone, Copy)]
enum Probe {
    Add,
    Query([u8; 16]),
    Release,
}

/// 実機の順の呼び出し。尋ねるインターフェイスは実機の尋ねた IID (三つ目が IWICBitmap)。
const PROBES: [Probe; 8] = [
    Probe::Add,
    Probe::Add,
    Probe::Query(guid(0xFA5B_7BEF, 0xAE88, 0x47BD, [0xBA, 0xB5, 0xF0, 0x53, 0x4C, 0x43, 0x16, 0x01])),
    Probe::Query(guid(0x4494_94BC, 0xB468, 0x4927, [0x96, 0xD7, 0xBA, 0x90, 0xD3, 0x1A, 0xB5, 0x05])),
    Probe::Release,
    Probe::Release,
    Probe::Query(guid(0x0000_0121, 0xA8F2, 0x4877, [0xBA, 0x0A, 0xFD, 0x2B, 0x66, 0x45, 0xFB, 0x94])),
    Probe::Query(guid(0x3D4C_0C61, 0x18A4, 0x41E4, [0xBD, 0x80, 0x48, 0x1A, 0x4F, 0xC9, 0xF4, 0x64])),
];

/// 作っている途中のビットマップ。
#[derive(Clone, Copy, Debug, Save)]
pub struct Job {
    /// 描画先。
    #[save(1)]
    target: u32,
    /// 源。
    #[save(2)]
    source: u32,
    /// 出力先。
    #[save(3)]
    out: u32,
    /// 記述の形式と透けの扱い。
    #[save(4)]
    asked: [u32; 2],
    /// 一インチの点の数。
    #[save(5)]
    dots: [Real; 2],
}

/// 源の形式から決まった、作るビットマップ。
#[derive(Clone, Copy, Debug, Save)]
pub struct Made {
    /// 源の形式。
    #[save(1)]
    kind: Source,
    /// ビットマップの形式。
    #[save(2)]
    format: Format,
}

/// ロックした源。
#[derive(Clone, Copy, Debug, Save)]
pub struct Lent {
    /// 作るもの。
    #[save(1)]
    job: Job,
    /// 源の形式。
    #[save(2)]
    made: Made,
    /// 大きさ。
    #[save(3)]
    pixels: [u32; 2],
    /// 源の答えた IWICBitmap。
    #[save(4)]
    bitmap: u32,
    /// ロック。
    #[save(5)]
    lock: u32,
}

/// ロックを返し終えた後にすること。
#[derive(Clone, Debug, Save)]
pub enum Finish {
    /// この失敗を答える。
    #[save(1)]
    Fail(#[save(1)] u32),
    /// 写した画素でビットマップを作る。
    #[save(2)]
    Build(#[save(1)] Image),
}

/// 源を呼んだ後の続き。
#[derive(Clone, Debug, Save)]
pub enum Step {
    /// 形式を聞いた。
    #[save(1)]
    Format(#[save(1)] Job),
    /// [`PROBES`] の `at` 番目を呼んだ。
    #[save(2)]
    Probed {
        #[save(1)]
        job: Job,
        #[save(2)]
        made: Made,
        #[save(3)]
        at: u32,
        /// 源の答えた IWICBitmap (答えなければ 0)。
        #[save(4)]
        bitmap: u32,
    },
    /// 大きさを聞いた。
    #[save(3)]
    Sized {
        #[save(1)]
        job: Job,
        #[save(2)]
        made: Made,
        #[save(3)]
        bitmap: u32,
    },
    /// 画素を写した。
    #[save(4)]
    Copied {
        #[save(1)]
        job: Job,
        #[save(2)]
        made: Made,
        /// 大きさ。
        #[save(3)]
        pixels: [u32; 2],
        /// 一行のバイト数。
        #[save(4)]
        stride: u32,
        /// 写し先のブロック。
        #[save(5)]
        block: u32,
    },
    /// Lock を呼んだ。
    #[save(5)]
    Locked(#[save(1)] Lent),
    /// 画素の番地を聞いた。
    #[save(6)]
    Pointed(#[save(1)] Lent),
    /// 行の幅を聞いた。
    #[save(7)]
    Strided {
        #[save(1)]
        lent: Lent,
        /// 画素の番地。
        #[save(2)]
        data: u32,
    },
    /// IWICBitmap を返した。
    #[save(8)]
    Dropped {
        #[save(1)]
        job: Job,
        /// ロック (取れなかったら 0)。
        #[save(2)]
        lock: u32,
        #[save(3)]
        then: Finish,
    },
    /// ロックを返した。
    #[save(9)]
    Unlocked {
        #[save(1)]
        job: Job,
        #[save(2)]
        then: Finish,
    },
}

/// 源 `source` の `slot` 番目の方法を引数 `args` で呼び、戻ったら `step` を続ける。
///
/// # 契約
/// - 拒む: 源の表を読めなければ access violation の答え
/// - 後: 引数の先頭に源を足した方法の呼び出し @test(sake::guests d2dwic::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表を読むために借りる
///
/// 篩型で絞らない: 番号はどの値でも (表から読むだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, u32, u32, Vec<Arg>, Step) -> Result<Reply, End>)]
fn asked(ctx: &mut Ctx<'_, '_, D2d1>, source: u32, slot: u32, args: Vec<Arg>, step: Step) -> Result<Reply, End> {
    match ctx.method_at(source, slot)? {
        Ok(function) => {
            let args = core::iter::once(Arg::Value(source)).chain(args).collect();
            Ok(sake::win::leaf::call(ctx, function, args, &super::Next::Wic(step)))
        }
        Err(raised) => Ok(raised),
    }
}

/// ID2D1RenderTarget::CreateBitmapFromWicBitmap。
///
/// # 契約
/// - 拒む: 描画先のポインタでないか、NULL の出力先なら `End`
/// - 後: 点の数の誤りは NULL を書いた E_INVALIDARG。他は源の形式を聞く @test(sake::guests d2dwic::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 記述を読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_from_wic(ctx: &mut Ctx<'_, '_, D2d1>, (this, source, properties, out): (ComObject, Va, Va, Va)) -> Result<Reply, End> {
    let dots_of_target = target(ctx.dll(), API, this.0)?.dots;
    given(API, &[out])?;
    let [format, alpha, across, down] = if properties.get() == 0 {
        [0; 4]
    } else {
        match ctx.read_or_raise::<[u32; 4]>(properties)? {
            Ok(words) => words,
            Err(raised) => return Ok(raised),
        }
    };
    // 記述が無ければ 96、点の数がどちらも 0 の記述は描画先の点の数。
    let default = if properties.get() == 0 { [DPI; 2] } else { dots_of_target };
    let Some(dots) = sake_vector::form::dots(reals([across, down]), default) else {
        return refused(ctx, API, out, Refused::Argument);
    };
    let job = Job { target: this.0, source: source.get(), out: out.get(), asked: [format, alpha], dots };
    asked(ctx, job.source, GET_PIXEL_FORMAT, vec![Arg::Block(vec![0; 16])], Step::Format(job))
}

/// HRESULT が失敗か。
const fn failed(result: u32) -> bool {
    result & 0x8000_0000 != 0
}

/// `job` を、源の答えた失敗 `result` で終える。
///
/// # 契約
/// - 拒む: 出力先が NULL なら `End`
/// - 後: 出力先に NULL を書いて `result` @test(sake::guests d2dwic::the_default_host_matches_windows)
/// - 変える: ctx.mem
/// - 失敗: 変えない ctx
///
/// 篩型で絞らない: 値はどの値でも
#[flux_rs::spec(fn(&mut Ctx<D2d1>, Job, u32) -> Result<Reply, End>)]
fn failure(ctx: &mut Ctx<'_, '_, D2d1>, job: Job, result: u32) -> Result<Reply, End> {
    super::factory::refuse(ctx, API, Va::new(job.out), result)
}

/// [`PROBES`] の `at` 番目を呼ぶ。呼び終えていれば大きさを聞く。
///
/// # 契約
/// - 拒む: [`asked`] の拒むもの
/// - 後: 次の呼び出し @test(sake::guests d2dwic::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表を読むために借りる
///
/// 篩型で絞らない: 番号はどの値でも (表の外なら大きさを聞く)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表を読むために借りる
///
/// 篩型で絞らない: 源の答えはどの値でも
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中で止まる
///
/// 篩型で絞らない: 源の答えはどの値でも
#[flux_rs::spec(fn(&mut Ctx<D2d1>, Step, u32, &[Vec<u8>]) -> Result<Reply, End>)]
pub(super) fn returned(ctx: &mut Ctx<'_, '_, D2d1>, step: Step, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
    match step {
        Step::Format(job) => {
            if failed(result) {
                return failure(ctx, job, result);
            }
            let guid: &[u8; 16] = contents.first().and_then(|bytes| bytes.first_chunk()).ok_or(state("GetPixelFormat に渡した場所"))?;
            let [format, alpha] = job.asked;
            let made = Source::of(guid).ok_or(Refused::PixelFormat).and_then(|kind| kind.bitmap(format, alpha).map(|format| Made { kind, format }));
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
            let (stride, size) = match made.kind.lines(pixels) {
                Ok(lines) => lines,
                Err(why) => return refused(ctx, API, Va::new(job.out), why),
            };
            if bitmap != 0 {
                let lent = Lent { job, made, pixels, bitmap, lock: 0 };
                let args = vec![Arg::Block(whole(pixels)), Arg::Value(LOCK_READ), Arg::Block(vec![0; 4])];
                return asked(ctx, bitmap, LOCK, args, Step::Locked(lent));
            }
            let Some(block) = needs::block(ctx, size.max(1))? else {
                return refused(ctx, API, Va::new(job.out), Refused::Memory);
            };
            let args = vec![Arg::Block(whole(pixels)), Arg::Value(stride), Arg::Value(size), Arg::Value(block)];
            asked(ctx, job.source, COPY_PIXELS, args, Step::Copied { job, made, pixels, stride, block })
        }
        Step::Copied { job, made, pixels, stride, block } => {
            let answer = copied(ctx, job, made, (pixels, stride, block), result);
            if !needs::free_block(ctx, block) {
                return Err(state("WIC の写し先"));
            }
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表を読むために借りる
///
/// 篩型で絞らない: 値はどの値でも
#[flux_rs::spec(fn(&mut Ctx<D2d1>, Lent, Finish) -> Result<Reply, End>)]
fn dropped(ctx: &mut Ctx<'_, '_, D2d1>, lent: Lent, then: Finish) -> Result<Reply, End> {
    asked(ctx, lent.bitmap, RELEASE, Vec::new(), Step::Dropped { job: lent.job, lock: lent.lock, then })
}

/// ロックを返した後で、答えを出す。
///
/// # 契約
/// - 拒む: 出力先が NULL なら `End`
/// - 後: 失敗を答えるか、ビットマップを作って S_OK @test(sake::guests d2dwic::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を作った後で書く途中で止まる
///
/// 篩型で絞らない: 値はどの値でも
#[flux_rs::spec(fn(&mut Ctx<D2d1>, Job, Finish) -> Result<Reply, End>)]
fn finished(ctx: &mut Ctx<'_, '_, D2d1>, job: Job, then: Finish) -> Result<Reply, End> {
    match then {
        Finish::Fail(result) => failure(ctx, job, result),
        Finish::Build(image) => keep(ctx, API, job.target, Thing::Bitmap(Bitmap::plain(image, job.dots)), Va::new(job.out)),
    }
}

/// 一行 `stride` バイトで番地 `data` から並ぶ画素の、大きさ `pixels` の絵。
///
/// # 契約
/// - 拒む: 画素を持てない大きさなら `End`
/// - 後: 読めれば絵、触れられなければ access violation の答え @test(sake::guests d2dwic::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 行の途中で止まる
///
/// 篩型で絞らない: 大きさと番地はどの値でも
#[flux_rs::spec(fn(&mut Ctx<D2d1>, Made, ([u32; _], u32, u32)) -> Result<Result<Image, Reply>, End>)]
fn image_from(ctx: &mut Ctx<'_, '_, D2d1>, made: Made, (pixels, stride, data): ([u32; 2], u32, u32)) -> Result<Result<Image, Reply>, End> {
    let [width, height] = pixels;
    let mut image = Image::new(pixels, made.format).ok_or(unsupported(API, D2d1Case::HugeImage))?;
    let (row_bytes, _) = made.kind.lines([width, 1]).map_err(|_| unsupported(API, D2d1Case::HugeImage))?;
    let mut line = vec![0; host_len(row_bytes)];
    for row in 0..height {
        let (process, at) = (ctx.process(), ctx.at());
        if let Err(raised) = abi::read_into(process, ctx.env(), Va::new(data.wrapping_add(row.wrapping_mul(stride))), &mut line).or_raise(at)? {
            return Ok(Err(raised));
        }
        image.put_row(0, row, &line);
    }
    Ok(Ok(image))
}

/// 写し先のブロックに源の書いた画素で、ビットマップを作る。
///
/// # 契約
/// - 拒む: 画素を持てない大きさなら `End`
/// - 後: 写しの失敗はその答え、幅が 0 なら E_INVALIDARG で NULL を書き、他はビットマップを作って S_OK @test(sake::guests d2dwic::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を作った後で書く途中で止まる
///
/// 篩型で絞らない: 大きさと番地はどの値でも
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
