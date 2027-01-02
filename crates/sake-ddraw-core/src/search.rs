//! EnumSurfaces と EnumAttachedSurfaces: 作った面を記述で選ぶ列挙と、作れる面の列挙。どちらも呼び返しを一つずつ呼ぶ。
//!
//! 規則は Windows 実機の出力 (guest/ddlisted.golden・guest/ddsearch.golden・guest/ddfound.golden)。
//!
//! 実機 (guest/ddenumref.golden): 呼び返しへ渡す面は参照を一つ足してある (呼び返しの中で 2、手放さなければ列挙の後も 2)。
//! まだ渡していない面を呼び返しの中で参照が尽きるまで手放すと、その面は渡さない (drop-calls=1)。作れる面の列挙の面は NULL。

mod creatable;
mod modes;
mod request;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use core::marker::PhantomData;

use sake_raster::geom::Size;
use sake_save::Save;
use sake_winapi::args::{ComObject, Flags, Param};
use sake_num::host_len;
use sake_winapi::guest::Va;
use sake_winapi::invoke::{Argument, Invoke};
use sake_winapi::portable::PortableArgs;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use crate::borrow::Surfaces;
use crate::codes::{DD_OK, E_INVALIDARG};
use crate::create::NewFace;
use crate::create::face::Face;
use crate::device7::broken;
use crate::faces::SurfaceVersion;
use crate::objects::{Kind, Table};
use crate::surface::describe;
use crate::wire::{DESC_LEN, Layout as _, SurfaceDesc};

pub use creatable::Creatable;
pub use modes::{EnumModes, ModeCall, Modes};
pub use request::Search;

/// 列挙が外に頼むこと。
#[derive(Debug, PartialEq, Eq)]
pub enum WalkAsk {
    /// 画面の大きさ。
    Screen,
    /// 面のインターフェイスの区画を一つ作る。
    Face(NewFace),
    /// 呼び返しを呼ぶ。
    Call(Invoke),
}

/// [`WalkAsk`] の答え。
#[derive(Debug, PartialEq, Eq)]
pub enum Told {
    /// 画面の大きさ。
    Screen(Size<i32>),
    /// 作った区画の番地。
    Face(u32),
    /// 呼び返しの戻り値。
    Returned(u32),
}

impl Ask for WalkAsk {
    type Reply = Told;
}

/// 列挙を始めたときに並べた面: 番地と作った順の番号。
///
/// 呼び返しの中でゲストは面を手放し (参照が尽きれば消える)、同じ番地に新しいオブジェクトを作りうる。並べたときに
/// 確かめた「面がある」は、呼び返しが戻った後には信じられないので、番号で照らし直してから届く。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Listed {
    at: u32,
    serial: u64,
}

impl Listed {
    /// 並べた面が今もあれば (同じ番地に同じ番号の面)、その番地。
    fn live(self, table: &Table) -> Option<u32> {
        let object = table.objects.get(&self.at)?;
        (object.serial == self.serial && matches!(object.kind, Kind::Surface(_))).then_some(self.at)
    }
}

/// 列挙の渡すもの。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
enum Rest {
    /// 作った面の残り (末尾が次)。
    Made(Vec<Listed>),
    /// 画面の大きさを待つ、作れる面の列挙。
    Asking(Creatable),
    /// 作れる面の残り。
    Creatable(Creatable),
}

/// 残りから取り出したもの。
enum Picked {
    /// 画面の大きさが要る。
    Screen,
    /// 作れる面の記述。
    Described(Vec<u8>),
    /// 作った面の本体。
    Surface(u32),
    /// 残りが無い。
    End,
}

/// 並べた面の末尾から、もう無い面を除いて取り出した、まだある面。
fn next_live(rest: &mut Vec<Listed>, table: &Table) -> Option<u32> {
    while let Some(listed) = rest.pop() {
        if let Some(core) = listed.live(table) {
            return Some(core);
        }
    }
    None
}

/// 面の列挙の続き: 呼び返しと、渡す面の版と、残り。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Walk {
    /// 呼び返しのアドレス。
    target: u32,
    /// 呼び返しに渡すデータ。
    context: u32,
    /// 渡す面の版。
    version: SurfaceVersion,
    /// 区画を作っている面の本体。
    making: Option<u32>,
    /// 残り。
    rest: Rest,
}

impl Walk {
    /// 面 `surfaces` (渡す順) の列挙。
    fn made(table: &Table, (target, context): (Va, Param), version: SurfaceVersion, surfaces: &[u32]) -> Result<Self, Halt> {
        let mut rest = Vec::new();
        for at in surfaces.iter().rev() {
            let object = table.objects.get(at).ok_or(broken("列挙の面のオブジェクト"))?;
            rest.push(Listed { at: *at, serial: object.serial });
        }
        Ok(Self { target: target.get(), context: context.0, version, making: None, rest: Rest::Made(rest) })
    }

    /// 面の番地 `face` と記述 `desc` で呼び返しを呼ぶ。
    fn call(self, face: u32, desc: Vec<u8>) -> Step<WalkAsk, Self> {
        let args = vec![Argument::Value(face), Argument::Block(desc), Argument::Value(self.context)];
        Step::Ask(WalkAsk::Call(Invoke { target: self.target, args }), self)
    }

    /// 本体 `core` の版の番地 `face` に参照を一つ足して、その記述で呼び返しを呼ぶ。
    fn give(self, table: &mut Table, core: u32, face: u32) -> Result<Step<WalkAsk, Self>, Halt> {
        table.retain(ComObject(face), 1)?;
        let form = self.version.form();
        let desc = describe(table.surface(core)?, 0, form).bytes_of(form).to_vec();
        Ok(self.call(face, desc))
    }

    /// 次に渡すものを残りから取り出す。
    fn pick(&mut self, table: &Table) -> Result<Picked, Halt> {
        Ok(match &mut self.rest {
            Rest::Asking(_) => Picked::Screen,
            Rest::Creatable(creatable) => match creatable.next()? {
                Some(desc) => Picked::Described(desc),
                None => Picked::End,
            },
            Rest::Made(rest) => match next_live(rest, table) {
                Some(core) => Picked::Surface(core),
                None => Picked::End,
            },
        })
    }

    /// 次の面か記述で呼び返しを呼ぶ。残りが無ければ DD_OK で終える。作れる面なら NULL と記述で呼ぶ。
    fn advance(mut self, table: &mut Table) -> Result<Step<WalkAsk, Self>, Halt> {
        let core = match self.pick(table)? {
            Picked::Screen => return Ok(Step::Ask(WalkAsk::Screen, self)),
            Picked::Described(desc) => return Ok(self.call(0, desc)),
            Picked::End => return Ok(Step::Done(Answer::new(DD_OK))),
            Picked::Surface(core) => core,
        };
        let face = Face::Surface { core, version: self.version };
        if let Some(at) = table.known_face(face)? {
            return self.give(table, core, at);
        }
        self.making = Some(core);
        Ok(Step::Ask(WalkAsk::Face(NewFace::Of(face)), self))
    }

    /// 頼みの答えを受けて続ける。作った面の列挙は、呼び返しが 0 なら DD_OK で終える。実機: 作れる面の列挙は 0 でも止まらない (guest/ddlisted.golden)。
    fn told(mut self, table: &mut Table, told: Told) -> Result<Step<WalkAsk, Self>, Halt> {
        match told {
            Told::Screen(screen) => {
                let Rest::Asking(mut creatable) = self.rest else { return Err(broken("頼んでいない画面の大きさ")) };
                creatable.screen = screen;
                self.rest = Rest::Creatable(creatable);
                self.advance(table)
            }
            Told::Face(at) => {
                let core = self.making.take().ok_or(broken("頼んでいない面の区画"))?;
                table.add_face(Face::Surface { core, version: self.version }, at)?;
                self.give(table, core, at)
            }
            Told::Returned(0) if matches!(self.rest, Rest::Made(_)) => Ok(Step::Done(Answer::new(DD_OK))),
            Told::Returned(_) => self.advance(table),
        }
    }
}

/// 面の列挙の、初めの手。
pub trait Walking {
    /// 引数の組。
    type Args: PortableArgs;

    /// 引数を確かめ、並べる面を決めて最初の手を返す。
    ///
    /// # Errors
    ///
    /// 答えずに止まる訳。
    fn begin(state: Surfaces<'_>, args: Self::Args) -> Result<Step<WalkAsk, Walk>, Halt>;
}

/// [`Walking`] を [`Operation`] にする。
pub struct Walked<T>(PhantomData<T>);

impl<T: Walking> Operation for Walked<T> {
    type Args = T::Args;
    type State<'a> = Surfaces<'a>;
    type Ask = WalkAsk;
    type Next = Walk;

    fn start(state: Surfaces<'_>, args: T::Args) -> Result<Step<WalkAsk, Walk>, Halt> {
        T::begin(state, args)
    }

    fn resume(state: Surfaces<'_>, walk: Walk, told: Told) -> Result<Step<WalkAsk, Walk>, Halt> {
        walk.told(state.table, told)
    }
}

/// EnumSurfaces。実機どおり、この DirectDraw の面のうち旗と記述の選ぶものを作ったのと逆の順で呼び返す。呼び返しが NULL か、四つの組でない旗か、
/// 作った面の全てでないのに記述が NULL か、記述の大きさが版のものでなければ E_INVALIDARG、次に [`Search`] の断る記述の誤り。
pub struct EnumSurfaces;

impl Walking for EnumSurfaces {
    type Args = (ComObject, Flags, Va, Param, Va);

    fn begin(mut state: Surfaces<'_>, (this, flags, desc, context, target): Self::Args) -> Result<Step<WalkAsk, Walk>, Halt> {
        let refused = |value| Ok(Step::Done(Answer::new(value)));
        let draw = state.table.draw_version(this.0)?;
        let version = draw.surface();
        let form = version.form();
        let Some(search) = Search::of_flags(flags.0) else { return refused(E_INVALIDARG) };
        if target.get() == 0 || desc.get() == 0 && search != Search::All || desc.get() != 0 && state.words::<1>(desc)? != [form.size()] {
            return refused(E_INVALIDARG);
        }
        // DDSURFACEDESC は DDSURFACEDESC2 の先頭と同じ並びなので、後ろの欄を 0 にして読む。
        let mut bytes = if desc.get() == 0 { Vec::new() } else { state.read(desc, host_len(form.size()))? };
        bytes.resize(host_len(DESC_LEN), 0);
        let asked = SurfaceDesc::read(&bytes).ok_or(broken("構造体の長さ"))?;
        if let Err(error) = search.accepts(&asked) {
            return refused(error);
        }
        if search == Search::Creatable {
            let creatable = Creatable::new(asked, this.0, draw, state.table.exclusive(this.0)?);
            return Walk { target: target.get(), context: context.0, version, making: None, rest: Rest::Asking(creatable) }.advance(state.table);
        }
        // 実機: 面は作ったのと逆の順で並ぶ (ddcaps.golden — 先に 3D の面)。
        let mut surfaces = Vec::new();
        for at in state.table.children(state.table.core_of(this.0)).into_iter().rev() {
            let Kind::Surface(made) = state.table.kind(at)? else { continue };
            let wanted = match search {
                Search::Match => request::answers(&asked, &describe(made, 0, form)),
                Search::Other => !request::answers(&asked, &describe(made, 0, form)),
                Search::All | Search::Creatable => true,
            };
            if wanted {
                surfaces.push(at);
            }
        }
        Walk::made(state.table, (target, context), version, &surfaces)?.advance(state.table)
    }
}

/// EnumAttachedSurfaces。付いている面を順に、呼んだ版の [`SurfaceVersion::attached`] の番地で呼び返す。呼び返しが NULL なら E_INVALIDARG。
pub struct EnumAttached;

impl Walking for EnumAttached {
    type Args = (ComObject, Param, Va);

    fn begin(state: Surfaces<'_>, (this, context, target): Self::Args) -> Result<Step<WalkAsk, Walk>, Halt> {
        let version = state.table.surface_version(this.0)?.attached();
        if target.get() == 0 {
            return Ok(Step::Done(Answer::new(E_INVALIDARG)));
        }
        let attached = state.table.attachments(this.0)?;
        Walk::made(state.table, (target, context), version, &attached)?.advance(state.table)
    }
}
