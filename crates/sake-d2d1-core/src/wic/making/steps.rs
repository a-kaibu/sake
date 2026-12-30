//! 源の方法が戻った後の続き。

use sake_geom::Point;
use sake_num::{guid, host_len};
use sake_vector::image::Image;
use sake_winapi::args::ComObject;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::{Argument, Invoke, Returned, Slot};
use sake_winapi::step::{Answer, Halt, Step};
use sake_winapi::word::Word;

use super::{Copying, Finish, Job, Lent, Made, Sourced, Sourcing, Stepped, Waiting, failed, turned_down};
use crate::Refused;
use crate::cases::D2d1Case;
use crate::drawing::{put, refused};
use crate::answers::hresult;
use crate::made::{Keeping, Kept, Maker, S_OK};
use crate::places::Table;
use crate::wic::{Named, Source};

/// Lock の読むための旗 (WICBitmapLockRead)。
const LOCK_READ: u32 = 2;

/// 形式の後、大きさを聞くまでの呼び出し。
#[derive(Clone, Copy)]
enum Probe {
    Add,
    Query([u8; 16]),
    Release,
}

/// IWICBitmap を尋ねる呼び出しの番号。
const BITMAP_PROBE: u32 = 6;

/// 実機の順の呼び出し。尋ねるインターフェイスは実機の尋ねた IID (七つ目が IWICBitmap)。
const PROBES: [Probe; 8] = [
    Probe::Add,
    Probe::Add,
    Probe::Query(guid(0xFA5B7BEF_AE88_47BD_BAB5_F0534C431601)),
    Probe::Query(guid(0x449494BC_B468_4927_96D7_BA90D31AB505)),
    Probe::Release,
    Probe::Release,
    Probe::Query(guid(0x00000121_A8F2_4877_BA0A_FD2B6645FB94)),
    Probe::Query(guid(0x3D4C0C61_18A4_41E4_BD80_481A4FC9F464)),
];

/// 源の呼び出し。
#[derive(Clone, Copy)]
pub(super) enum Call {
    AddRef(u32),
    Release(u32),
    Query(u32, [u8; 16]),
    Size(u32),
    Format(u32),
    Copy { source: u32, pixels: [u32; 2], stride: u32, size: u32, block: u32 },
    Lock { bitmap: u32, pixels: [u32; 2] },
    Stride(u32),
    Data(u32),
}

/// 語の並びのバイト。
fn bytes(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|word| word.to_le_bytes()).collect()
}

/// 呼び出し `call` を頼み、戻ったら `next` を続ける。
pub(super) fn calls(guest: &mut Guest<'_>, call: Call, next: Waiting) -> Stepped {
    let out = || Argument::Block(vec![0; 4]);
    let (object, slot, rest) = match call {
        Call::AddRef(object) => (object, Slot::ADD_REF, Vec::new()),
        Call::Release(object) => (object, Slot::RELEASE, Vec::new()),
        Call::Query(object, iid) => (object, Slot::QUERY_INTERFACE, vec![Argument::Block(iid.to_vec()), out()]),
        Call::Size(source) => (source, Slot(3), vec![out(), out()]),
        Call::Format(source) => (source, Slot(4), vec![Argument::Block(vec![0; 16])]),
        Call::Copy { source, pixels: [width, height], stride, size, block } => {
            let whole = Argument::Block(bytes(&[0, 0, width, height]));
            (source, Slot(7), vec![whole, Argument::Value(stride), Argument::Value(size), Argument::Value(block)])
        }
        Call::Lock { bitmap, pixels: [width, height] } => {
            (bitmap, Slot(8), vec![Argument::Block(bytes(&[0, 0, width, height])), Argument::Value(LOCK_READ), out()])
        }
        Call::Stride(lock) => (lock, Slot(4), vec![out()]),
        Call::Data(lock) => (lock, Slot(5), vec![out(), out()]),
    };
    let invoke = Invoke::method(guest, (ComObject(object), Word::Narrow), slot, rest)?;
    Ok(Step::Ask(Sourcing::Call(invoke), next))
}

/// HRESULT が失敗か。
const fn is_failure(result: u32) -> bool {
    result & 0x8000_0000 != 0
}

/// 源が `bytes` の先頭に書いた語。
fn word(blocks: &[Vec<u8>], at: usize) -> Result<u32, Halt> {
    let first = blocks.get(at).and_then(|bytes| bytes.first_chunk());
    first.map(|word| u32::from_le_bytes(*word)).ok_or_else(|| refused(D2d1Case::UnmeasuredSource))
}

/// 答えの戻り。
fn returned(reply: Sourced) -> Result<Returned, Halt> {
    match reply {
        Sourced::Returned(returned) => Ok(returned),
        Sourced::Block(_) | Sourced::Freed | Sourced::Kept(_) => Err(refused(D2d1Case::UnmeasuredSource)),
    }
}

/// `at` 番目の呼び出し。呼び終えていれば大きさを聞く。
fn probe(guest: &mut Guest<'_>, job: Job, made: Made, (at, bitmap): (u32, u32)) -> Stepped {
    let next = Waiting::Probed { job, made, at, bitmap };
    match usize::try_from(at).ok().and_then(|at| PROBES.get(at)) {
        Some(Probe::Add) => calls(guest, Call::AddRef(job.source), next),
        Some(Probe::Release) => calls(guest, Call::Release(job.source), next),
        Some(Probe::Query(iid)) => calls(guest, Call::Query(job.source, *iid), next),
        None => calls(guest, Call::Size(job.source), Waiting::Sized { job, made, bitmap }),
    }
}

/// `at` 番目の答えを受けて、次を呼ぶ。
fn probed(guest: &mut Guest<'_>, job: Job, made: Made, (at, bitmap): (u32, u32), answer: &Returned) -> Stepped {
    let query = matches!(usize::try_from(at).ok().and_then(|at| PROBES.get(at)), Some(Probe::Query(_)));
    let answered = if query && !is_failure(answer.value) { word(&answer.blocks, 1)? } else { 0 };
    if answered != 0 && at != BITMAP_PROBE {
        return Err(refused(D2d1Case::UnmeasuredSource));
    }
    probe(guest, job, made, (at.wrapping_add(1), if at == BITMAP_PROBE { answered } else { bitmap }))
}

/// 源の形式の答え。
fn formatted(guest: &mut Guest<'_>, job: Job, answer: &Returned) -> Stepped {
    if is_failure(answer.value) {
        return failed(guest, job.out, answer.value);
    }
    let guid: &[u8; 16] = answer.blocks.first().and_then(|bytes| bytes.first_chunk()).ok_or_else(|| refused(D2d1Case::UnmeasuredSource))?;
    let [format, alpha] = job.asked;
    let made = Source::of(guid).ok_or(Refused::PixelFormat).and_then(|kind| kind.bitmap(Named { format, alpha }).map(|format| Made { kind, format }));
    match made {
        Ok(made) => probe(guest, job, made, (0, 0)),
        Err(why) => turned_down(guest, job.out, why),
    }
}

/// 大きさの答え。IWICBitmap があれば Lock し、無ければ写し先を頼む。
fn sized(guest: &mut Guest<'_>, job: Job, made: Made, bitmap: u32, answer: &Returned) -> Stepped {
    if is_failure(answer.value) {
        return failed(guest, job.out, answer.value);
    }
    let pixels = [word(&answer.blocks, 0)?, word(&answer.blocks, 1)?];
    let (stride, size) = match made.kind.lines(pixels.into()) {
        Ok(lines) => lines,
        Err(why) => return turned_down(guest, job.out, why),
    };
    if bitmap != 0 {
        let lent = Lent { job, made, pixels, bitmap, lock: 0 };
        return calls(guest, Call::Lock { bitmap, pixels }, Waiting::Locked(lent));
    }
    Ok(Step::Ask(Sourcing::Allocate(size.max(1)), Waiting::Allocating(Copying { job, made, pixels, stride }, size)))
}

/// 一行 `stride` バイトで番地 `data` から並ぶ画素の、大きさ `pixels` の絵。
fn image_from(guest: &mut Guest<'_>, made: Made, pixels: [u32; 2], (data, stride): (u32, u32)) -> Result<Image, Halt> {
    let [width, height] = pixels;
    let mut image = Image::new(pixels, made.format).ok_or_else(|| refused(D2d1Case::HugeImage))?;
    let (row_bytes, _) = made.kind.lines([width, 1].into()).map_err(|_| refused(D2d1Case::HugeImage))?;
    let mut line = vec![0; host_len(row_bytes)];
    for row in 0..height {
        guest.read_into(Va::new(Table { base: data, stride }.at(row)), &mut line)?;
        image.put_row(Point { x: 0, y: row }, &line);
    }
    Ok(image)
}

/// ロックを返した後で、答えを出す。
fn finished(maker: &mut Maker<'_>, job: Job, then: Finish) -> Stepped {
    match then {
        Finish::Fail(result) => failed(&mut maker.guest, job.out, result),
        Finish::Build(image) => {
            let device = maker.resources.target_device(job.target).ok_or_else(|| refused(D2d1Case::NotObject))?;
            let kept = Kept::Pixels { image, dots: job.dots, options: job.options };
            Ok(Step::Ask(Sourcing::Keep(Keeping { device, kept }), Waiting::Keeping { out: job.out }))
        }
    }
}

/// 源の答えた IWICBitmap を返す。
fn dropped(guest: &mut Guest<'_>, lent: Lent, then: Finish) -> Stepped {
    calls(guest, Call::Release(lent.bitmap), Waiting::Dropped { job: lent.job, lock: lent.lock, then })
}

/// 写し終えた画素で次にすることを決め、写し先を返す。
fn copied(guest: &mut Guest<'_>, copying: Copying, block: u32, result: u32) -> Stepped {
    let Copying { job, made, pixels, stride } = copying;
    let then = if is_failure(result) {
        Finish::Fail(result)
    } else if pixels[0] == 0 {
        Finish::Fail(hresult(Refused::Argument)?)
    } else {
        Finish::Build(image_from(guest, made, pixels, (block, stride))?)
    };
    Ok(Step::Ask(Sourcing::Free(block), Waiting::Freed { job, then }))
}

/// ロックした源の方法の答え。
fn locked(guest: &mut Guest<'_>, lent: Lent, next: &Waiting, answer: &Returned) -> Stepped {
    if is_failure(answer.value) {
        return dropped(guest, lent, Finish::Fail(answer.value));
    }
    match next {
        Waiting::Locked(_) => {
            let lent = Lent { lock: word(&answer.blocks, 1)?, ..lent };
            calls(guest, Call::Data(lent.lock), Waiting::Pointed(lent))
        }
        Waiting::Pointed(_) => {
            let data = word(&answer.blocks, 1)?;
            calls(guest, Call::Stride(lent.lock), Waiting::Strided { lent, data })
        }
        &Waiting::Strided { data, .. } => {
            let stride = word(&answer.blocks, 0)?;
            let image = image_from(guest, lent.made, lent.pixels, (data, stride))?;
            dropped(guest, lent, Finish::Build(image))
        }
        Waiting::Format(_)
        | Waiting::Probed { .. }
        | Waiting::Sized { .. }
        | Waiting::Allocating(..)
        | Waiting::Copied(..)
        | Waiting::Freed { .. }
        | Waiting::Dropped { .. }
        | Waiting::Unlocked { .. }
        | Waiting::Keeping { .. } => Err(refused(D2d1Case::UnmeasuredSource)),
    }
}

/// 頼みの答えを受けて、次を決める。
pub(super) fn resume(mut maker: Maker<'_>, next: Waiting, reply: Sourced) -> Stepped {
    match next {
        Waiting::Format(job) => formatted(&mut maker.guest, job, &returned(reply)?),
        Waiting::Probed { job, made, at, bitmap } => probed(&mut maker.guest, job, made, (at, bitmap), &returned(reply)?),
        Waiting::Sized { job, made, bitmap } => sized(&mut maker.guest, job, made, bitmap, &returned(reply)?),
        Waiting::Allocating(copying, size) => match reply {
            Sourced::Block(Some(block)) => {
                let Copying { job, pixels, stride, .. } = copying;
                calls(&mut maker.guest, Call::Copy { source: job.source, pixels, stride, size, block }, Waiting::Copied(copying, block))
            }
            Sourced::Block(None) => turned_down(&mut maker.guest, copying.job.out, Refused::Memory),
            Sourced::Returned(_) | Sourced::Freed | Sourced::Kept(_) => Err(refused(D2d1Case::UnmeasuredSource)),
        },
        Waiting::Copied(copying, block) => copied(&mut maker.guest, copying, block, returned(reply)?.value),
        Waiting::Freed { job, then } | Waiting::Unlocked { job, then } | Waiting::Dropped { job, lock: 0, then } => finished(&mut maker, job, then),
        Waiting::Dropped { job, lock, then } => calls(&mut maker.guest, Call::Release(lock), Waiting::Unlocked { job, then }),
        Waiting::Locked(lent) | Waiting::Pointed(lent) | Waiting::Strided { lent, .. } => locked(&mut maker.guest, lent, &next, &returned(reply)?),
        Waiting::Keeping { out } => match reply {
            Sourced::Kept(address) => {
                put(&mut maker.guest, Va::new(out), &[address])?;
                Ok(Step::Done(Answer::new(S_OK)))
            }
            Sourced::Returned(_) | Sourced::Block(_) | Sourced::Freed => Err(refused(D2d1Case::UnmeasuredSource)),
        },
    }
}
