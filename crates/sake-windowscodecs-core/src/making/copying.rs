//! 源の画素を新しいビットマップへ写すことと、写した後。

use sake_image::Palette;
use sake_winapi::guest::Va;
use sake_winapi::invoke::Argument;
use sake_winapi::step::Step;

use super::types::Copying;
use super::{COPY_PIXELS, Next, RELEASE, State, Stepped, Wanted, asking, called, done, failed, misplaced};
use crate::answering::foreign;
use crate::bitmap::{Bitmap, Held, Pixels};
use crate::grid::Grid;
use crate::lock::Locks;
use crate::object::Object;

/// 写しの始め。毎回読むビットマップは画素を写さず、他はビットマップのブロックを頼む。
pub(super) fn copy(state: &State<'_>, copying: Copying) -> Stepped {
    if copying.view {
        return viewed(state, copying);
    }
    Ok(Step::Ask(Wanted::Placed { format: copying.format, size: copying.rect.size }, Next::Placed(copying)))
}

/// 源に渡したパレットの中身。
fn colors(state: &State<'_>, palette: u32) -> Result<Option<Palette>, crate::answering::Stop> {
    if palette == 0 {
        return Ok(None);
    }
    match state.objects.kind_ref(palette) {
        Some(Object::Palette(colors)) => Ok(Some(colors.clone())),
        _ => Err(foreign().into()),
    }
}

/// 写し終えたビットマップの中身。
const fn bitmap(copying: Copying, palette: Option<Palette>, pixels: Pixels) -> Bitmap {
    Bitmap { size: copying.rect.size, format: copying.format, resolution: copying.resolution, palette, locks: Locks::Free, pixels }
}

/// 源を毎回読むビットマップを作り、源の参照を一つ持つ。
fn viewed(state: &State<'_>, copying: Copying) -> Stepped {
    let object = Box::new(Object::Bitmap(bitmap(copying, colors(state, copying.palette)?, Pixels::Guest(copying.source))));
    let next = Next::Made { add_ref: Some(copying.source), out: copying.out };
    Ok(Step::Ask(Wanted::Object { drop: copying.palette, object }, next))
}

/// ブロックを取った後: 源の CopyPixels を呼ぶ。取れなければパレットを離してその HRESULT。
pub(super) fn placed(state: &mut State<'_>, next: Next, placed: Result<Held, u32>) -> Stepped {
    let Next::Placed(copying) = next else { return Err(misplaced()) };
    let held = match placed {
        Ok(held) => held,
        Err(code) => return Ok(Step::Ask(Wanted::Release { palette: copying.palette, block: 0 }, Next::Failed(code))),
    };
    let rect = copying.rect;
    let bytes = Grid { at: held.at, stride: held.stride }.wrapped_area(rect.size.height);
    let edges = [rect.x, rect.y, rect.size.width, rect.size.height];
    let args = vec![
        Argument::Block(edges.iter().flat_map(|word| word.to_le_bytes()).collect()),
        Argument::Value(held.stride),
        Argument::Value(bytes),
        Argument::Value(held.at),
    ];
    called(&mut state.guest, (copying.source, state.word), COPY_PIXELS, args, Next::Pixels(copying, held))
}

/// 画素を写した後でビットマップを作る。源の失敗は、ブロックとパレットを離してそのまま返す。
pub(super) fn finished(state: &State<'_>, copying: Copying, held: Held, result: u32) -> Stepped {
    if failed(result) {
        return Ok(Step::Ask(Wanted::Release { palette: copying.palette, block: held.at }, Next::Failed(result)));
    }
    let colors = colors(state, copying.palette)?;
    if copying.fill.is_some() {
        return Ok(Step::Ask(Wanted::Release { palette: copying.palette, block: 0 }, Next::Filled { copying, held, colors }));
    }
    let object = Box::new(Object::Bitmap(bitmap(copying, colors, Pixels::Held(held))));
    Ok(Step::Ask(Wanted::Object { drop: copying.palette, object }, Next::Made { add_ref: None, out: copying.out }))
}

/// 物を作った後: 出力先に書き、源の参照を持つ物なら AddRef を呼ぶ。パレットを作ったなら色を写させる。
pub(super) fn made(state: &mut State<'_>, next: Next, address: u32) -> Stepped {
    match next {
        Next::Palette(copying) => asking::palette(state, Copying { palette: address, ..copying }),
        Next::Made { add_ref, out } => {
            state.guest.write(Va::new(out), &address.to_le_bytes())?;
            match add_ref {
                Some(source) => asking::add_ref(state, source),
                None => Ok(done(0)),
            }
        }
        Next::Format(_) | Next::Query(_) | Next::Size(_) | Next::Resized(_) | Next::Again(_) | Next::Resolution(..) | Next::Colors(_) | Next::Placed(_) | Next::Pixels(..) | Next::Failed(_) | Next::Filled { .. } | Next::Released(_) | Next::Discarded(_) | Next::Ended => Err(misplaced()),
    }
}

/// パレットやブロックを離した後。
pub(super) fn released(state: &mut State<'_>, next: Next) -> Stepped {
    match next {
        Next::Failed(result) => Ok(done(result)),
        Next::Filled { copying, held, colors } => {
            let fill = copying.fill.ok_or_else(misplaced)?;
            // 写しの間に源がこのビットマップを使って写し終えていれば、後の写しは捨てる。
            if !matches!(state.objects.kind_ref(fill.this), Some(Object::GuestBitmap(_))) {
                return Ok(Step::Ask(Wanted::Release { palette: 0, block: held.at }, Next::Discarded(fill)));
            }
            *state.objects.kind_mut(fill.this).ok_or_else(foreign)? = Object::Bitmap(bitmap(copying, colors, Pixels::Held(held)));
            called(&mut state.guest, (copying.source, state.word), RELEASE, Vec::new(), Next::Released(fill))
        }
        Next::Discarded(fill) => Ok(Step::Ask(Wanted::Use(fill), Next::Ended)),
        Next::Format(_) | Next::Query(_) | Next::Size(_) | Next::Resized(_) | Next::Again(_) | Next::Resolution(..) | Next::Palette(_) | Next::Colors(_) | Next::Placed(_) | Next::Pixels(..) | Next::Made { .. } | Next::Released(_) | Next::Ended => Err(misplaced()),
    }
}
