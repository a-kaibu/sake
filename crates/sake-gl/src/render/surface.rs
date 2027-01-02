//! 面を使う仕事の進め方: 描く先の大きさと画素の置き方に合わせ、前の面の画素を描く先から読み、描いて、書いた行を戻す。読む側か描く側に
//! フレームバッファーを結んでいれば、付けた画像に行う。

use core::ops::Range;

use sake_gdi32_core::dc::Hgdi;
use sake_geom::Size;
use sake_mem::guest::Va;
use sake_save::Save;
use sake_winapi::step::Halt;

use sake_core::end::Broken;

use super::job::Job;
use super::pixels::{self, Rows};
use super::{Refusal, refusal};
use crate::error::GlError;
use crate::driver::Stage;
use crate::driver::calls::Wgl;
use crate::driver::surfacing::{Surfaced, Surfacing};
use crate::frame::pen::writable;
use crate::frame::{Frame, Plane, planes, read_plane};
use crate::framebuffer::{self, Way};
use crate::names::Side;
use crate::surface::Aim;

/// 面を使っている仕事。
#[derive(Clone, Debug, Save)]
pub struct Active {
    job: Job,
    /// 今の文脈を付けた DC。
    dc: u32,
    /// 待っている頼み。
    wait: Wait,
    /// 描く所のある行と、触れられなかった番地。
    rows: Option<Rows>,
    /// 読む側の面の写しと色を読む面。
    taken: Option<(Frame, Option<Plane>)>,
}

/// 待っている頼み。
#[derive(Clone, Copy, Debug, Save)]
enum Wait {
    /// DC が何か。
    Aim,
    /// 画素の置き方。
    Cells,
    /// 前の面の行。
    Read {
        /// 読んだ後に書く行の下と上。
        written: [u32; 2],
    },
    /// 行の書き込み。
    Write,
}

/// 頼みと続き。
type Asked = Option<(Surfacing, Active)>;

/// 仕事を始める。今の文脈に描く先が無ければ何もしない。
pub(super) fn begin(state: &Wgl<'_>, job: Job) -> Option<(Surfacing, Active)> {
    let (dc, ..) = state.driver.aimed(state.thread)?;
    Some((Surfacing::Aim(dc), Active { job, dc: dc.0, wait: Wait::Aim, rows: None, taken: None }))
}

/// 頼みが済んだ仕事を進める。終われば `None`。
pub(super) fn resume(state: &mut Wgl<'_>, active: Active, replied: Surfaced) -> Result<Asked, Refusal> {
    let Some((_, target, number)) = state.driver.aimed(state.thread) else { return Ok(None) };
    match (active.wait, replied) {
        (Wait::Aim, Surfaced::Aim(aim)) => {
            // ウィンドウの全体の DC は文脈に付けられない (wglMakeCurrent が止める) ので、大きさを合わせる先にならない。
            if let Some(Aim::Live { size: Size { width, height }, .. }) = aim {
                state.driver.fit(target, number, Size { width, height });
            }
            Ok(Some((Surfacing::Cells { dc: Hgdi(active.dc), format: number.format() }, Active { wait: Wait::Cells, ..active })))
        }
        (Wait::Cells, Surfaced::Cells(cells)) => {
            if let Some(stage) = state.driver.stage(state.thread) {
                stage.frame.dress(cells);
            }
            dressed(state, active)
        }
        (Wait::Read { written }, Surfaced::Rows(held)) => {
            let [low, high] = written;
            if let Some(stage) = state.driver.stage(state.thread) {
                let read = read_rows(stage.context, stage.frame, &active);
                stage.frame.seat(read, held);
            }
            draw(state, active, low..high)
        }
        (Wait::Write, Surfaced::Written(spare)) => {
            state.driver.keep(spare);
            after(state, active, false)
        }
        (Wait::Aim | Wait::Cells | Wait::Read { .. } | Wait::Write, _) => Err(refusal(active.job.api(), Halt::Broken(Broken::State("頼みと違う答えが返った")))),
    }
}

/// 面を合わせた後。描く所の行を読み、面に触れる。
fn dressed(state: &mut Wgl<'_>, mut active: Active) -> Result<Asked, Refusal> {
    match pixels::prepare(state, &active.job)? {
        pixels::Prepared::Skip => Ok(None),
        pixels::Prepared::Ready(rows) => {
            active.rows = rows;
            access(state, active)
        }
    }
}

/// 今の仕事が読む側の面の写しを取る仕事か、と、面への触れ方と向き。
fn manner(active: &Active) -> (bool, Touch, Way) {
    let snapshot = active.taken.is_none() && matches!(active.job, Job::Copy { apart: true, .. } | Job::Blit(_));
    let touch = if snapshot {
        Touch::Read
    } else {
        match active.job {
            Job::Read(_) | Job::Whole(..) | Job::Part(..) => Touch::Read,
            Job::Accum(..) | Job::Copy { apart: false, .. } => Touch::Both,
            Job::Raster(_) | Job::Rectangle(_) | Job::Shape(..) | Job::Clear(_) | Job::Copy { apart: true, .. } | Job::Blit(_) | Job::Pixels(..) | Job::Bits(..) => Touch::Draw,
        }
    };
    (snapshot, touch, if touch == Touch::Read { Way::Read } else { Way::Draw })
}

/// 面への触れ方。前の面の画素を描く先から読むか、描く先へ書くかが決まる。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Touch {
    /// 描く (glDrawBuffer の面の、書いてよい行)。
    Draw,
    /// 読む (glReadBuffer の面)。
    Read,
    /// 読んで描く。
    Both,
}

/// 触れ方 `touch` で、面の下から数えた行のうち描く先から読む行と、描く先へ書く行。前の面に触れないなら空。書く行は、はさみの内側。
fn touched(context: &crate::context::Context, frame: &Frame, touch: Touch) -> (Range<u32>, Range<u32>) {
    let groups = &context.groups;
    let inside = writable(frame, groups);
    let written = if touch != Touch::Read && planes(frame.format(), groups.color.draw).contains(&Plane::Front) { inside.bottom..inside.top } else { 0..0 };
    let whole = touch != Touch::Draw && read_plane(groups.read) == Plane::Front;
    (if whole { 0..frame.bounds().top } else { written.clone() }, written)
}

fn read_rows(context: &crate::context::Context, frame: &Frame, active: &Active) -> Range<u32> {
    let (_, touch, _) = manner(active);
    touched(context, frame, touch).0
}

/// 面に触れる。フレームバッファーを結んでいれば付けた画像に、そうでなければ読む行を頼むか、そのまま描く。
fn access(state: &mut Wgl<'_>, active: Active) -> Result<Asked, Refusal> {
    let (_, touch, way) = manner(&active);
    let Some((context, shared)) = state.driver.current_state(state.thread) else { return Ok(None) };
    let resolving = match &active.job {
        Job::Read(_) | Job::Copy { .. } | Job::Whole(..) | Job::Part(..) => true,
        Job::Blit(blit) => blit.is_scaled(),
        Job::Raster(_) | Job::Rectangle(_) | Job::Shape(..) | Job::Clear(_) | Job::Accum(..) | Job::Pixels(..) | Job::Bits(..) => false,
    };
    if resolving && framebuffer::reads_samples(context, shared) {
        context.record(GlError::InvalidOperation);
        return Ok(None);
    }
    if context.framebuffers.current(way).is_some() {
        let snapshot = manner(&active).0;
        let mut active = active;
        let api = active.job.api();
        if let Some(made) = framebuffer::render(context, shared, way, |context, shared, frame| pixels::draw(&active, Stage { context, shared, frame })) {
            pixels::finish(state, &mut active, made).map_err(|halt| refusal(api, halt))?;
        }
        return after(state, active, snapshot);
    }
    let Some(Stage { context, frame, .. }) = state.driver.stage(state.thread) else { return Ok(None) };
    let (read, written) = touched(context, frame, touch);
    if read.is_empty() {
        return draw(state, active, written);
    }
    let ask = Surfacing::Read { api: active.job.api(), dc: Hgdi(active.dc), rows: read };
    Ok(Some((ask, Active { wait: Wait::Read { written: [written.start, written.end] }, ..active })))
}

/// 描いて、書いた行を戻す。
fn draw(state: &mut Wgl<'_>, mut active: Active, written: Range<u32>) -> Result<Asked, Refusal> {
    let (api, snapshot) = (active.job.api(), manner(&active).0);
    let Some(stage) = state.driver.stage(state.thread) else { return Ok(None) };
    let made = pixels::draw(&active, stage);
    pixels::finish(state, &mut active, made).map_err(|halt| refusal(api, halt))?;
    let front = state.driver.aimed(state.thread).map(|(_, target, _)| (target, Plane::Front));
    let Some(strip) = front.and_then(|front| state.driver.strip(front, written.clone())) else { return after(state, active, snapshot) };
    Ok(Some((Surfacing::Write { api, dc: Hgdi(active.dc), first: written.start, rows: strip }, Active { wait: Wait::Write, ..active })))
}

/// 面に触れ終えた。写しを取ったなら本体へ進み、そうでなければ終える。
fn after(state: &mut Wgl<'_>, active: Active, snapshot: bool) -> Result<Asked, Refusal> {
    if snapshot {
        return if active.taken.is_some() { access(state, active) } else { Ok(None) };
    }
    if let Some(Rows { stopped: Some(at), .. }) = &active.rows {
        // 触れられなかった番地をもう一度読むと、同じ例外になる。
        state.guest.read::<1>(Va::new(*at)).map_err(|halt| refusal(active.job.api(), halt))?;
    }
    if let Job::Bits(bitmap, _) = &active.job
        && let Some((context, _)) = state.driver.current_state(state.thread)
    {
        context.groups.current.raster.advance(bitmap.step);
    }
    Ok(None)
}

impl Active {
    /// 描く仕事。
    pub(super) const fn job(&self) -> &Job {
        &self.job
    }

    /// 描く所の行。
    pub(super) const fn rows(&self) -> Option<&Rows> {
        self.rows.as_ref()
    }

    /// 読む側の面の写し。
    pub(super) const fn taken(&self) -> Option<&(Frame, Option<Plane>)> {
        self.taken.as_ref()
    }

    /// 読む側の面の写しを覚える。
    pub(super) fn take(&mut self, frame: Frame, color: Side) {
        self.taken = Some((frame, (color != Side::None).then(|| read_plane(color))));
    }
}
