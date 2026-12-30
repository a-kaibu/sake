//! gluNewQuadric などの処理の関数。設定は Windows と同じくゲストのヒープの GLUquadric に置き、立体は opengl32 の呼び出しと
//! 同じ道 ([`render`]) で出す。

use core::convert::Infallible;

use sake_core::end::Broken;
use sake_mem::guest::Va;
use sake_winapi::alloc::{Heap, Heaped};
use sake_winapi::guest::Guest;
use sake_winapi::invoke::{Argument, Invoke};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::{DrawStyle, Fault, Normals, Orientation, Quadric, Shape, Sink, Stroke, draw};
use crate::cases::GlCase;
use crate::command::Command;
use crate::driver::calls::Wgl;
use crate::order::Order;
use crate::render::{self, Stepped};

mod settings;
#[cfg(test)]
mod tests;

pub use settings::{Facing, Normal, Reporter, Set, Setter, Setting, Style, Texture};

const DONE: Answer = Answer::new(0);

/// GLU_ERROR (gluQuadricCallback の種類)。
const ON_ERROR: u32 = 100_103;
/// GLU_INVALID_ENUM。
const INVALID_ENUM: u32 = 100_900;
/// GLU_INVALID_VALUE。
const INVALID_VALUE: u32 = 100_901;

/// ゲストの GLUquadric の語の並び。
#[derive(Clone, Copy)]
struct Kept {
    /// 設定。
    quadric: Quadric,
    /// 誤りを知らせる関数。0 なら知らせない。
    on_error: u32,
}

impl Kept {
    const NEW: Kept = Kept { quadric: Quadric::NEW, on_error: 0 };

    /// 番地 `at` の並びを読む。知らない番号を持つ並びは扱わない。
    fn read(guest: &mut Guest<'_>, at: Va) -> Result<Kept, Halt> {
        let bytes = guest.read::<20>(at)?;
        let mut words = [0; 5];
        for (word, bytes) in words.iter_mut().zip(bytes.as_chunks::<4>().0) {
            *word = u32::from_le_bytes(*bytes);
        }
        let [normals, textured, orientation, style, on_error] = words;
        let (Some(normals), Some(orientation), Some(style)) = (Normals::from_number(normals), Orientation::from_number(orientation), DrawStyle::from_number(style)) else {
            return Err(Halt::Refused(GlCase::BrokenQuadric.into()));
        };
        Ok(Kept { quadric: Quadric { normals, textured: textured != 0, orientation, style }, on_error })
    }

    /// 番地 `at` に並びを置く。
    fn write(self, guest: &mut Guest<'_>, at: Va) -> Result<(), Halt> {
        let Quadric { normals, textured, orientation, style } = self.quadric;
        let words = [normals.number(), u32::from(textured), orientation.number(), style.number(), self.on_error];
        let mut bytes = [0; 20];
        for (into, word) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(words) {
            *into = word.to_le_bytes();
        }
        guest.write(at, &bytes)
    }
}

/// 誤り `code` を知らせる呼び出し。知らせる関数が無ければ `None`。
fn report(on_error: u32, code: u32) -> Option<Invoke> {
    (on_error != 0).then(|| Invoke { target: on_error, args: vec![Argument::Value(code)] })
}

const fn unexpected() -> Halt {
    Halt::Broken(Broken::State("ヒープの頼みと違う種類の答え"))
}

/// gluNewQuadric。初めの設定の GLUquadric の番地を返す (確保できなければ 0)。
#[derive(Debug)]
pub struct New;

impl Operation for New {
    type Args = ();
    type State<'a> = Guest<'a>;
    type Ask = Heap;
    type Next = ();

    fn start(_: Guest<'_>, (): ()) -> Result<Step<Heap, ()>, Halt> {
        Ok(Step::Ask(Heap::Take(20), ()))
    }

    fn resume(mut guest: Guest<'_>, (): (), taken: Heaped) -> Result<Step<Heap, ()>, Halt> {
        let Heaped::Block(block) = taken else { return Err(unexpected()) };
        let Some(at) = block else { return Ok(Step::Done(DONE)) };
        Kept::NEW.write(&mut guest, Va::new(at))?;
        Ok(Step::Done(Answer::new(at)))
    }
}

/// gluDeleteQuadric。ブロックをヒープに返す (NULL は何もしない)。
#[derive(Debug)]
pub struct Delete;

impl Operation for Delete {
    type Args = (Va,);
    type State<'a> = ();
    type Ask = Heap;
    type Next = ();

    fn start((): (), (quad,): (Va,)) -> Result<Step<Heap, ()>, Halt> {
        Ok(if quad.get() == 0 { Step::Done(DONE) } else { Step::Ask(Heap::Free(quad.get()), ()) })
    }

    fn resume((): (), (): (), freed: Heaped) -> Result<Step<Heap, ()>, Halt> {
        match freed {
            Heaped::Freed(true) => Ok(Step::Done(DONE)),
            Heaped::Freed(false) => Err(Halt::Refused(GlCase::BrokenQuadric.into())),
            Heaped::Block(_) | Heaped::Size(_) | Heaped::Foreign => Err(unexpected()),
        }
    }
}

/// 立体の呼び出しを並べる受け手。
struct Strokes(Vec<Order>);

impl Sink for Strokes {
    type Stop = Infallible;

    fn put(&mut self, stroke: Stroke) -> Result<(), Infallible> {
        self.0.push(match stroke {
            Stroke::Begin(outline) => Command::Begin(outline.number()).into(),
            Stroke::End => Order::End,
            Stroke::Normal(to) => Command::Normal(to).into(),
            Stroke::TexCoord([s, t]) => Command::TexCoord([s, t, 0.0, 1.0]).into(),
            Stroke::Vertex([x, y, z]) => Command::Vertex([x, y, z, 1.0]).into(),
        });
        Ok(())
    }
}

/// 立体を描く呼び出しの次の一手。
#[derive(Debug)]
pub enum Drawing {
    /// 面の頼みに答えながら進める。
    Render(Box<Stepped>),
    /// 範囲の外の引数を知らせて、0 を返す。
    Report(Invoke),
    /// 何もせず 0 を返す。
    Nothing,
}

/// GLUquadric `quad` の設定で立体 `shape` を描く (gluSphere・gluCylinder・gluDisk・gluPartialDisk)。
///
/// # Errors
///
/// 読めない番地、GLUquadric でない中身、法線の値の無い描き方。
///
/// # 契約
/// - 後: 範囲の外の引数は何も出さず、知らせる関数があれば呼ぶ @test(a_bad_radius_draws_nothing) @test(sake::guests gluquad::the_default_host_matches_windows)
pub fn solid(mut state: Wgl<'_>, quad: Va, shape: Shape) -> Result<Drawing, Halt> {
    let Kept { quadric, on_error } = Kept::read(&mut state.guest, quad)?;
    let mut strokes = Strokes(Vec::new());
    let Ok(drawn) = draw(quadric, shape, &mut strokes);
    Ok(match drawn {
        Ok(()) => Drawing::Render(Box::new(render::run(state, strokes.0))),
        Err(Fault::InvalidValue) => match report(on_error, INVALID_VALUE) {
            Some(invoke) => Drawing::Report(invoke),
            None => Drawing::Nothing,
        },
        Err(Fault::UnsetNormals) => return Err(Halt::Refused(GlCase::UnsetNormals.into())),
    })
}
