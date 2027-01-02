//! 書く前に、絵だけが使う画素にする処理。写しと分け合っていれば、新しい画素を確保して写してから分かれる (guest/gdipshare.golden)。

use sake_gdiplus_rules::effect::Blur;
use sake_gdiplus_rules::frames::Animation;
use sake_gdiplus_rules::loaded::RawFormat;
use sake_gdiplus_rules::pixel::palette::Palette;
use sake_gdiplus_rules::loaded::Resolution;
use sake_gdiplus_rules::pixel::gdi::{Flags, split_flags};
use sake_gdiplus_rules::pixel::plane::Plane;
use sake_gdiplus_rules::status::Status;
use sake_save::Save;
use sake_winapi::alloc::Allocate;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Step};

use crate::cases::GdiplusCase;
use crate::image::calls::{State, keyed};
use crate::image::create::{MOST_SIDE, owned_size};
use crate::image::leave::{Discard, leave, lost};
use crate::image::lock::{Blocking, blocked, lend, writing};
use crate::objects::{answer, held};

/// 画素を分けた後で書くもの。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Job {
    /// 何も書かない (分けるだけ)。
    Split,
    /// 一つの画素を色で書く。
    Pixel {
        /// 列。
        x: u32,
        /// 行。
        y: u32,
        /// 不透明度を掛けない色 (ARGB)。
        color: u32,
    },
    /// GIF のコマの画素を置く。
    Frame {
        /// コマの番目。
        index: u32,
    },
    /// 長方形の画素をぼかす。
    Blur {
        /// 効果の引数。
        params: Blur,
        /// 左・上・幅・高さ。
        area: [u32; 4],
    },
    /// パレットを替える。
    Palette {
        /// パレットの印。
        flags: u32,
        /// 色の並び。
        colors: Vec<u32>,
    },
    /// 画素を貸し出す。
    Lock {
        /// 長方形の番地 (0 は全体)。
        rect: u32,
        /// 貸し出しの印。
        flags: u32,
        /// 色の並びの番号。
        code: u32,
        /// 記述の番地。
        out: u32,
    },
}

impl Job {
    /// 画素かパレットを書くか。読むだけの貸し出しは書かない (guest/gdipcba.golden)。
    const fn writes(&self) -> bool {
        match self {
            Job::Split | Job::Pixel { .. } | Job::Blur { .. } | Job::Palette { .. } => true,
            Job::Frame { .. } => false,
            Job::Lock { flags, .. } => writing(*flags),
        }
    }
}

/// 確保を待つ画素と、その後で書くもの。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Splitting {
    /// 絵のポインタ。
    image: u32,
    /// 確保できたら `scan0` を入れる画素の並び。
    plane: Plane,
    /// 書くもの。
    job: Job,
}

/// 確保を待っているもの。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Waiting {
    /// 分け合う画素から分かれる画素。
    Split(Splitting),
    /// 画素を貸し出すブロック。
    Block(Blocking),
}

/// 絵 `image` の画素をその絵だけが使うようにしてから `job` を書く。分け合っていれば、先に画素の確保を頼む。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、呼び元の画素が [`MOST_SIDE`] を超えれば `HugeImage`
/// - 後: 絵が NULL なら InvalidParameter。分け合っていなければ `job` の答え。画素の大きさが無ければ GenericError。他は確保を頼む @test(sake_gdiplus_core::image::calls::tests::write::a_shared_image_is_split_before_writing)
pub(crate) fn begin(state: State<'_>, image: u32, job: Job) -> Result<Step<Allocate, Waiting>, Halt> {
    let (key, sheet) = match keyed(state.images, state.sheets, image)? {
        Ok(found) => found,
        Err(status) => return Ok(Step::Done(answer(status))),
    };
    if sheet.users == 1 {
        return write(state, key, job);
    }
    let from = sheet.plane;
    if from.width > MOST_SIDE || from.height > MOST_SIDE {
        return Err(Halt::Refused(GdiplusCase::HugeImage.into()));
    }
    let size = sake_geom::Size { width: from.width, height: from.height };
    let Some((stride, bytes)) = owned_size(from.format, size) else { return Ok(Step::Done(answer(Status::GenericError))) };
    let plane = Plane { stride, scan0: 0, ..from };
    Ok(Step::Ask(Allocate(vec![bytes]), Waiting::Split(Splitting { image, plane, job })))
}

/// 確保した画素へ写して分かれ、書くものを書く。
///
/// # 契約
/// - 拒む: 画素に触れられなければ access violation
/// - 後: 確保できなければ最後のエラーが ERROR_NOT_ENOUGH_MEMORY の GenericError。他は、写しと分け合わない画素に絵を移してから `job` の答え @test(sake_gdiplus_core::image::calls::tests::write::a_shared_image_is_split_before_writing)
pub(crate) fn finish(mut state: State<'_>, next: Waiting, reply: Option<Vec<u32>>) -> Result<Step<Allocate, Waiting>, Halt> {
    let next = match next {
        Waiting::Split(splitting) => splitting,
        Waiting::Block(blocking) => return blocked(state, blocking, reply),
    };
    let taken = match take(&mut state, next.image, reply)? {
        Ok(taken) => taken,
        Err(answered) => return Ok(Step::Done(answered)),
    };
    let plane = Plane { scan0: taken.block, ..next.plane };
    copy(&mut state, &taken.plane, &plane)?;
    let (key, left) = adopt(&mut state, next.image, &taken, (plane, taken.resolution, split_kept(&taken, plane)))?;
    if left.is_some() {
        return Err(Halt::Broken(lost()));
    }
    write(state, key, next.job)
}

/// 分かれた画素の `GdipGetImageFlags` の答え。GIF は変えない。
const fn split_kept(taken: &Taken, plane: Plane) -> u32 {
    match taken.animated {
        Some(_) => taken.flags,
        None => split_flags(Flags { kept: taken.flags, plain: plane.format.image_flags() }),
    }
}

/// 確保した画素のブロックと、絵が今使っている画素。
pub(crate) struct Taken {
    /// 確保したブロック。
    pub(crate) block: u32,
    /// 今の画素の番号。
    shared: u32,
    /// 今の画素の並び。
    pub(crate) plane: Plane,
    /// パレット。
    palette: Palette,
    /// 解像度。
    pub(crate) resolution: Resolution,
    /// `GdipGetImageFlags` の答え。
    flags: u32,
    /// GIF の持ち物。
    pub(crate) animated: Option<Animated>,
}

/// 分かれた画素にも持つ GIF の持ち物。
pub(crate) struct Animated {
    animation: Animation,
    raw: RawFormat,
    written: bool,
    selected: bool,
    cached: bool,
}

impl Animated {
    /// プロパティをまだ読んでいないか。
    pub(crate) const fn unread(&self) -> bool {
        !self.cached
    }

    /// 回した後の持ち物。コマを持たないメモリの絵で、プロパティは読み終えたまま持つ。
    pub(crate) fn turned(self) -> Animated {
        let animation = Animation { count: 1, frames: Vec::new(), items: self.animation.items };
        Animated { animation, raw: RawFormat::Memory, cached: true, ..self }
    }
}

/// 確保の答えを受けて、絵 `image` の今の画素を読む。確保できないか絵が無ければ、関数の答え。
pub(crate) fn take(state: &mut State<'_>, image: u32, reply: Option<Vec<u32>>) -> Result<Result<Taken, Answer>, Halt> {
    let Some(block) = reply.and_then(|blocks| blocks.first().copied()) else {
        return Ok(Err(Answer::fail(WinError::NOT_ENOUGH_MEMORY, Status::GenericError.code())));
    };
    state.pixels.insert(block);
    let shared = match held(state.images, image)? {
        Ok(found) => found.sheet,
        Err(status) => return Ok(Err(answer(status))),
    };
    let Some(sheet) = state.sheets.held.get(&shared) else { return Err(Halt::Broken(lost())) };
    let animated = sheet.animation.clone().map(|animation| Animated { animation, raw: sheet.raw, written: sheet.written, selected: sheet.selected, cached: sheet.cached });
    Ok(Ok(Taken { block, shared, plane: sheet.plane, palette: sheet.palette.clone(), resolution: sheet.resolution, flags: sheet.flags, animated }))
}

/// 書き終えた画素 `plane` (解像度 `resolution`、印 `flags`) へ絵 `image` を移して、元の画素を手放す。番号と、手放した画素の後始末の頼みを返す。
pub(crate) fn adopt(state: &mut State<'_>, image: u32, taken: &Taken, (plane, resolution, flags): (Plane, Resolution, u32)) -> Result<(u32, Option<Discard>), Halt> {
    let Some(key) = state.sheets.add(plane, taken.palette.clone(), true) else { return Err(Halt::Refused(GdiplusCase::ObjectsRunOut.into())) };
    if let Some(sheet) = state.sheets.held.get_mut(&key) {
        (sheet.resolution, sheet.flags) = (resolution, flags);
        if let Some(animated) = &taken.animated {
            sheet.animation = Some(animated.animation.clone());
            (sheet.raw, sheet.written, sheet.selected, sheet.cached) = (animated.raw, animated.written, animated.selected, animated.cached);
        }
    }
    let left = leave(state.sheets, state.pixels, taken.shared).map_err(Halt::Broken)?;
    if let Some(image) = state.images.get_mut(&image) {
        image.sheet = key;
    }
    Ok((key, left))
}

/// 画素 `from` の行を全て `to` へ写す。
fn copy(state: &mut State<'_>, from: &Plane, to: &Plane) -> Result<(), Halt> {
    let span = to.span(to.width);
    for y in 0..to.height {
        let row = state.guest.read_vec(place(from, 0, y), span)?;
        state.guest.write(place(to, 0, y), &row)?;
    }
    Ok(())
}

/// 行 `y` の、横 `x` 番目の画素を含むバイトの番地。
pub(crate) fn place(plane: &Plane, x: u32, y: u32) -> Va {
    let (at, _) = plane.byte_of(sake_geom::Point { x, y });
    Va::new(at)
}

/// 画素の番号 `key` に `job` を書く。
fn write(mut state: State<'_>, key: u32, job: Job) -> Result<Step<Allocate, Waiting>, Halt> {
    let Some(sheet) = state.sheets.held.get_mut(&key) else { return Err(Halt::Broken(lost())) };
    sheet.written |= job.writes();
    match job {
        Job::Split => Ok(Step::Done(answer(Status::Ok))),
        Job::Frame { index } => Ok(Step::Done(crate::image::frames::place_frame(&mut state.guest, sheet, index)?)),
        Job::Palette { flags, colors } => {
            sheet.palette = Palette { flags, colors };
            Ok(Step::Done(answer(Status::Ok)))
        }
        Job::Blur { params, area } => {
            let plane = sheet.plane;
            Ok(Step::Done(crate::effect::apply::run(&mut state.guest, &plane, params, area)?))
        }
        Job::Pixel { x, y, color } => {
            if sheet.loan.is_some() {
                return Ok(Step::Done(answer(sheet.busy)));
            }
            let (plane, palette) = (sheet.plane, &sheet.palette);
            Ok(Step::Done(crate::image::pixel::put(&mut state.guest, &plane, palette, (x, y), color)?))
        }
        Job::Lock { rect, flags, code, out } => lend(state, key, (rect, flags, code, out)),
    }
}
