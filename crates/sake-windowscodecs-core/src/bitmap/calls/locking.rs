//! IWICBitmap::Lock。ブロックと物を作ること、画素を写すこと、ゲストの作った源を呼ぶことは殻で、[`Wanted`] で頼む。
//!
//! 全て Windows 実機 (guest/wicbitmap.golden・guest/wicwrap.golden・guest/wicsection.golden・guest/wicview.golden・guest/wiclazy.golden)
//! で測った。
//! - 始まりがバイトの途中の据え付けと、源を読むビットマップの据え付けは、別のブロックに写しを作る。
//! - ゲストの作った源を毎回読むビットマップは、矩形をブロックに源から写す。源が断れば据え付けない。

use sake_core::end::Broken;
use sake_image::{Rect, Size};
use sake_winapi::args::{ComObject, Flags};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::{Argument, Returned};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::{Bitmap, Pixels};
use crate::answering::{Stop, foreign, given, settled};
use crate::bitmap::{Held, Lock, Place};
use crate::buffer::Lines;
use crate::grid::{Grid, column};
use crate::guestly::{failed, method, words_at};
use crate::lock::{Access, Locks};
use crate::object::Object;
use crate::rect::inside;
use crate::refusal::{Refusal, code};
use crate::source::Objects;

mod asks;
#[cfg(test)]
mod tests;

pub use asks::{Next, Request, Supplied, Wanted};

/// IWICBitmapSource の表の CopyPixels の位置。
const COPY_PIXELS: u32 = 7;

/// 借りる状態。
pub struct State<'a> {
    /// WIC の物の表。
    pub objects: &'a mut Objects,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// 進む先。
type Stepped = Result<Step<Wanted, Next>, Halt>;

/// 行の幅と置き場の番地の格子。
const fn grid(held: Held) -> Grid {
    Grid { at: held.at, stride: held.stride }
}

impl State<'_> {
    /// `this` のビットマップ。
    fn bitmap(&mut self, this: u32) -> Result<&mut Bitmap, Halt> {
        if let Object::Bitmap(bitmap) = self.objects.kind_mut(this).ok_or_else(foreign)? { Ok(bitmap) } else { Err(foreign()) }
    }

    /// 矩形を読んで確かめる。NULL は全体。
    fn part(&mut self, rect: Va, size: Size) -> Result<Rect, Stop> {
        let words = if rect.get() == 0 { [0, 0, size.width.cast_signed(), size.height.cast_signed()] } else { words_at(&mut self.guest, rect)? };
        Ok(inside(words, size)?)
    }

    /// 引数と据え付けを確かめる。
    fn checked(&mut self, this: u32, rect: Va, flags: u32, out: Va) -> Result<Request, Stop> {
        given(out.get())?;
        let access = Access::of(flags)?;
        let size = self.bitmap(this)?.size;
        let rect = self.part(rect, size)?;
        self.bitmap(this)?.locks.locked(access)?;
        Ok(Request { this, flags, rect, out })
    }

    /// 重ねた後の据え付け。
    fn taken(&mut self, request: Request) -> Result<Locks, Stop> {
        let access = Access::of(request.flags)?;
        Ok(self.bitmap(request.this)?.locks.locked(access)?)
    }

    /// `this` の参照を一つ増やして、据え付けの物を作る頼みを出す。
    fn attach(&mut self, request: Request, locks: Locks, lock: Lock) -> Stepped {
        self.bitmap(request.this)?.locks = locks;
        self.objects.add_ref(request.this, foreign())?;
        Ok(Step::Ask(Wanted::Object(Box::new(Object::Lock(lock))), Next::Made(request.out)))
    }

    /// 画素を持つビットマップの据え付けを続ける。
    fn loaded(&mut self, request: Request) -> Stepped {
        let access = Access::of(request.flags).map_err(|_| Halt::Broken(Broken::State("据え付けの旗")))?;
        let pixels = self.bitmap(request.this)?.pixels;
        if access.write && matches!(pixels, Pixels::Section { .. }) {
            return Ok(Step::Done(Answer::new(code(Refusal::AccessDenied))));
        }
        if matches!(pixels, Pixels::View(_)) { self.noticed(request) } else { Ok(Step::Ask(Wanted::Notice, Next::Noticed(request))) }
    }

    /// ブロックの中を指すか、写しを頼む。
    fn noticed(&mut self, request: Request) -> Stepped {
        let locks = match self.taken(request) {
            Ok(locks) => locks,
            Err(stop) => return settled(Err(stop)).map(Step::Done),
        };
        let bitmap = self.bitmap(request.this)?;
        let (format, pixels) = (bitmap.format, bitmap.pixels);
        let Request { this, rect, .. } = request;
        let first = column(format, rect.x);
        match pixels {
            Pixels::Held(held) | Pixels::Section { held, .. } if first.aligned => {
                let lines = Lines { row: format.row_bytes(rect.size.width), stride: held.stride, height: rect.size.height };
                let (Ok(across), Ok(bytes)) = (u32::try_from(first.byte), u32::try_from(lines.span())) else {
                    return Ok(Step::Done(Answer::new(code(Refusal::ValueOverflow))));
                };
                let lock = Lock { bitmap: this, size: rect.size, format, stride: held.stride, at: grid(held).shifted(across).row(rect.y), bytes, place: Place::Inside };
                self.attach(request, locks, lock)
            }
            Pixels::Held(_) | Pixels::Section { .. } | Pixels::Pending(_) | Pixels::View(_) | Pixels::Guest(_) => Ok(Step::Ask(Wanted::Copy { this, rect }, Next::Copied(request))),
        }
    }

    /// 写したブロックの据え付けの物を作る。書き戻すのは `back` の矩形。
    fn copied(&mut self, request: Request, block: Held, back: Option<Rect>) -> Stepped {
        let locks = match self.taken(request) {
            Ok(locks) => locks,
            Err(Stop::Refused(refusal)) => return Ok(Step::Ask(Wanted::Return { at: block.at }, Next::Refused(code(refusal)))),
            Err(Stop::Halted(halt)) => return Err(halt),
        };
        let format = self.bitmap(request.this)?.format;
        let size = request.rect.size;
        let bytes = grid(block).wrapped_area(size.height);
        let place = match back {
            Some(rect) => Place::Back(rect),
            None => Place::Copy,
        };
        self.attach(request, locks, Lock { bitmap: request.this, size, format, stride: block.stride, at: block.at, bytes, place })
    }

    /// 引数を確かめてから、ゲストの作った源 `source` を毎回読むビットマップはブロックを頼み、他は画素を持つ形で続ける。
    fn bitmap_lock(&mut self, this: u32, source: Option<u32>, rect: Va, flags: u32, out: Va) -> Stepped {
        let request = match self.checked(this, rect, flags, out) {
            Ok(request) => request,
            Err(stop) => return settled(Err(stop)).map(Step::Done),
        };
        let bitmap = self.bitmap(this)?;
        if let Some(source) = source {
            return Ok(Step::Ask(Wanted::Placed { format: bitmap.format, size: request.rect.size }, Next::Placed { request, rect, source }));
        }
        if matches!(bitmap.pixels, Pixels::Pending(_)) {
            return Ok(Step::Ask(Wanted::Load { this }, Next::Loaded(request)));
        }
        self.loaded(request)
    }
}

/// IWICBitmap::Lock。
pub struct LockBitmap;

impl Operation for LockBitmap {
    type Args = (ComObject, Va, Flags, Va);
    type State<'a> = State<'a>;
    type Ask = Wanted;
    type Next = Next;

    /// # 契約
    /// - 拒む: ビットマップでない物は `NotWicObject` で止まる。矩形を読めなければ access violation
    /// - 後: 出力先の NULL と読み書きの旗の無い語は E_INVALIDARG、矩形は CopyPixels と同じ規則、書く据え付けか書こうとする据え付けがあれば WINCODEC_ERR_ALREADYLOCKED。写していないビットマップは出力先だけ確かめて源を写すことを頼み、残りは据え付けの支度を頼む @test(sake::guests wicbitmap::the_default_host_matches_windows) @test(sake::guests wicwrap::the_default_host_matches_windows) @test(sake::guests wicview::the_default_host_matches_windows) @test(sake_windowscodecs_core::bitmap::calls::locking::tests::a_lock_points_into_or_copies_the_bitmap) @kani(wic_locks_exclude_writers)
    fn start(mut state: State<'_>, (this, rect, flags, out): Self::Args) -> Stepped {
        let this = this.0;
        match state.objects.kind_ref(this) {
            Some(Object::Bitmap(bitmap)) => {
                let source = bitmap.guest();
                state.bitmap_lock(this, source, rect, flags.0, out)
            }
            Some(Object::GuestBitmap(lazy)) => {
                let source = lazy.source;
                match given(out.get()) {
                    Ok(()) => Ok(Step::Ask(Wanted::Fill { this, source, rect: rect.get(), flags: flags.0, out: out.get() }, Next::Filled)),
                    Err(refusal) => Ok(Step::Done(Answer::new(code(refusal)))),
                }
            }
            _ => Err(foreign()),
        }
    }

    /// # 契約
    /// - 拒む: 出力先に書けなければ access violation。共有メモリのビットマップを書く据え付けは E_ACCESSDENIED、源の失敗はそのまま返してブロックを返す。写す間に据え付けが重ねられなくなれば WINCODEC_ERR_ALREADYLOCKED
    /// - 後: 据え付けの物を出力先に書いて S_OK @test(sake::guests wicsection::the_default_host_matches_windows) @test(sake::guests wicview::the_default_host_matches_windows) @test(sake_windowscodecs_core::bitmap::calls::locking::tests::a_lock_points_into_or_copies_the_bitmap)
    fn resume(mut state: State<'_>, next: Next, supplied: Supplied) -> Stepped {
        match (next, supplied) {
            (Next::Loaded(request), Supplied::Done) => state.loaded(request),
            (Next::Noticed(request), Supplied::Done) => state.noticed(request),
            (Next::Copied(request), Supplied::Block(block)) => {
                let write = Access::of(request.flags).is_ok_and(|access| access.write);
                let back = write.then_some(request.rect);
                state.copied(request, block, back)
            }
            (Next::Placed { request, rect, source }, Supplied::Block(block)) => {
                let bytes = grid(block).wrapped_area(request.rect.size.height);
                let args = [source, rect.get(), block.stride, bytes, block.at].map(Argument::Value).to_vec();
                let call = method(&mut state.guest, source, COPY_PIXELS, args)?;
                Ok(Step::Ask(Wanted::Call(call), Next::Called { request, block }))
            }
            (Next::Called { block, .. }, Supplied::Returned(Returned { value, .. })) if failed(value) => Ok(Step::Ask(Wanted::Return { at: block.at }, Next::Refused(value))),
            (Next::Called { request, block }, Supplied::Returned(_)) => state.copied(request, block, None),
            (Next::Refused(value), Supplied::Done) => Ok(Step::Done(Answer::new(value))),
            (Next::Made(out), Supplied::Made(address)) => {
                state.guest.write(out, &address.to_le_bytes())?;
                Ok(Step::Done(Answer::new(0)))
            }
            _ => Err(Halt::Broken(Broken::State("据え付けの頼みと違う答えが届いた"))),
        }
    }
}
