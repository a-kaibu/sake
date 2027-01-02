//! 描画命令の記録 (ID2D1CommandList)。装置の文脈の描く先にすると、塗りと Clear を描かずに覚え、DrawImage がそのときの変換を合わせて描く
//! (guest/d2dlist.golden: 再生した画素は、同じ呼び出しを直接描いた画素と同じ)。

use sake_save::Save;
use sake_vector::cover::device;
use sake_vector::figure::Figure;
use sake_vector::form::DPI;
use sake_vector::image::Pixel;
use sake_vector::layer::Layer;
use sake_vector::matrix::{IDENTITY, Matrix, product};
use sake_vector::paint::{Canvas, Placed, Source};
use sake_vector::queue::Step;
use sake_vector::real::Real;
use sake_winapi::args::ComObject;
use sake_winapi::step::{Answer, Halt};

use crate::canvases::{Place, Target};
use crate::canvases::clips::Targets;
use crate::cases::D2d1Case;
use crate::drawing::refused;

#[cfg(test)]
mod tests;

/// D2DERR_WRONG_STATE。
const WRONG_STATE: u32 = sake_vector::scene::WRONG_STATE;

/// 塗る形。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Shape {
    /// 長方形。
    Rect([Real; 4]),
    /// 図形。
    Figure(Figure),
    /// 描ける範囲の全て (Clear)。
    Whole,
}

/// 覚えた一つの塗り。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Command {
    /// 覚えたときの描く先の変換。
    pub world: Matrix,
    /// 覚えたときに縁を滑らかにしていたか。
    pub smooth: bool,
    /// 塗る形。
    pub shape: Shape,
    /// 透けを掛けた色。
    pub color: Pixel,
}

/// 記録の段階。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub enum State {
    /// 描き先にでき、塗りを足せる。
    #[default]
    Open,
    /// Close した。DrawImage できる。
    Closed,
    /// 閉じる前に DrawImage したか、二度 Close した。使えない。
    Broken,
}

/// 描画命令の記録。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct List {
    /// 覚えた塗り (後が上)。
    pub commands: Vec<Command>,
    /// 段階。
    pub state: State,
    /// 描く先にした文脈の、今の描く先としての参照があるか。描く先を替えるか Close が放す。
    pub pinned: bool,
}

impl List {
    /// 塗り `command` を足す。開いていなければ足さずに `false`。
    ///
    /// # 契約
    /// - 後: 開いている記録だけが伸びる @test(sake_d2d1_core::lists::tests::only_open_lists_take_commands) @test(sake::guests d2dlist::the_default_host_matches_windows)
    pub fn push(&mut self, command: Command) -> bool {
        let open = self.state == State::Open;
        if open {
            self.commands.push(command);
        }
        open
    }

    /// Close の HRESULT。開いていない記録は使えなくなる。
    ///
    /// # 契約
    /// - 後: 開いていれば閉じて 0、他は使えなくして D2DERR_WRONG_STATE @test(sake_d2d1_core::lists::tests::closing_twice_breaks) @test(sake::guests d2dlist::the_default_host_matches_windows)
    pub fn close(&mut self) -> u32 {
        let (state, code) = if self.state == State::Open { (State::Closed, 0) } else { (State::Broken, WRONG_STATE) };
        self.state = state;
        code
    }

    /// DrawImage が描けるか。閉じていない記録は使えなくなる。
    ///
    /// # 契約
    /// - 後: 閉じた記録だけが `true` @test(sake_d2d1_core::lists::tests::drawing_an_open_list_breaks_it) @test(sake::guests d2dlist::the_default_host_matches_windows)
    pub fn replayable(&mut self) -> bool {
        if self.state != State::Closed {
            self.state = State::Broken;
        }
        self.state == State::Closed
    }
}

/// 記録を番地で引く。
pub trait Lists {
    /// 番地 `at` の記録。記録でなければ `None`。
    fn list(&mut self, at: u32) -> Option<&mut List>;
    /// 描く先にした文脈が持った、番地 `at` の参照を一つ放す。
    fn unpin(&mut self, at: u32);
}

/// Flush か EndDraw で、持つ参照 `held` を残すものと放すものに分ける。`recording` は今の描く先の、開いた記録。
///
/// 描く先の開いた記録の参照だけが残る (guest/d2dbounds.golden の freed と drawn.first)。
///
/// # 契約
/// - 後: 残すものは `recording` だけで、他は順のまま放す @test(sake_d2d1_core::lists::tests::only_the_recording_list_stays_held)
#[must_use]
pub fn settled(held: Vec<u32>, recording: Option<u32>) -> (Vec<u32>, Vec<u32>) {
    held.into_iter().partition(|at| Some(*at) == recording)
}

/// Close の借りる状態。
pub struct Listing<'a> {
    /// 記録。
    pub lists: &'a mut dyn Lists,
}

/// ID2D1CommandList::Close。
///
/// # 契約
/// - 拒む: 記録でない
/// - 後: [`List::close`] の答えで、文脈の持つ参照があれば放す @test(sake_d2d1_core::lists::tests::closing_twice_breaks) @test(sake::guests d2dlist::the_default_host_matches_windows)
pub fn close(listing: Listing<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    let list = listing.lists.list(this.0).ok_or_else(|| refused(D2d1Case::NotObject))?;
    let code = list.close();
    if core::mem::take(&mut list.pinned) {
        listing.lists.unpin(this.0);
    }
    Ok(Answer::new(code))
}

/// 描画先が描く先にしている記録。
///
/// # 契約
/// - 後: 記録を描く先にしていなければ `None` @test(sake_d2d1_core::lists::tests::only_recording_targets_name_a_list)
#[must_use]
pub const fn recording(target: &Target) -> Option<u32> {
    match target.place {
        Place::Recording(list) => Some(list),
        Place::Window { .. } | Place::Bitmap(_) | Place::Context | Place::Bound(_) | Place::Wic { .. } | Place::Dc { .. } => None,
    }
}

/// 記録と再生が測った通りの描画先か。
///
/// # 契約
/// - 拒む: 点の数が 96 でないか、長さの単位が画素か、混ぜ方を変えた描画先は `UnmeasuredList`
/// - 後: 他は何もしない @test(sake_d2d1_core::lists::tests::only_plain_targets_record)
pub fn plain(target: &Target) -> Result<(), D2d1Case> {
    let dots = target.dots.iter().all(|dots| dots.equals(DPI));
    if dots && !target.modes.pixels() && target.modes.blend().is_none() { Ok(()) } else { Err(D2d1Case::UnmeasuredList) }
}

/// 記録を描く先にした描画先と、その記録。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Recorded {
    /// 描画先。
    pub target: u32,
    /// 記録。
    pub list: u32,
}

/// 塗り `shape` を色 `color` で、描画先 `this` の描く先の記録 `list` に覚える。
///
/// # 契約
/// - 拒む: 描画先でないか、[`plain`] でない描画先
/// - 後: 描いている間でないか、閉じた記録なら D2DERR_WRONG_STATE を覚える。他は塗りが記録の終わりにある @test(sake_d2d1_core::lists::tests::recording_outside_a_frame_is_recorded) @test(sake::guests d2dlist::the_default_host_matches_windows)
pub fn record<T: Targets + Lists + ?Sized>(things: &mut T, Recorded { target: this, list }: Recorded, (shape, color): (Shape, Pixel)) -> Result<Answer, Halt> {
    let held = things.drawn(this).ok_or_else(|| refused(D2d1Case::NotObject))?;
    plain(held).map_err(refused)?;
    if !held.scene.draws(held.state.tags) {
        return Ok(Answer::new(0));
    }
    let command = Command { world: held.state.matrix.map(Real::from_bits), smooth: held.state.smoothing == 0, shape, color };
    let taken = things.list(list).ok_or_else(|| refused(D2d1Case::NotObject))?.push(command);
    if !taken {
        things.drawn(this).ok_or_else(|| refused(D2d1Case::NotObject))?.record(WRONG_STATE);
    }
    Ok(Answer::new(0))
}

/// DrawImage が記録を置く所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Replay {
    /// 描く先の升目。
    pub canvas: Canvas,
    /// 置く位置のずれ。
    pub offset: Option<[Real; 2]>,
}

/// 記録の命令を、`replay` に置く命令の並び。Clear を持つ記録は透けた別の面に描いてから重ねる (guest/d2dlist.golden: 直接描いた画素と
/// 赤が 1 違う画素が、そう描くと同じになる)。
///
/// # 契約
/// - 拒む: [`placed`] と同じ
/// - 後: Clear があれば全体を 1 つのレイヤーで包んだ並び @test(sake_d2d1_core::lists::tests::cleared_lists_are_isolated) @test(sake::guests d2dlist::the_default_host_matches_windows)
pub fn steps(commands: &[Command], replay: Replay) -> Result<Vec<Step>, D2d1Case> {
    let mut made = Vec::new();
    for command in commands {
        made.extend(placed(command, replay)?);
    }
    if commands.iter().any(|command| command.shape == Shape::Whole) {
        let area = replay.canvas.area;
        made.insert(0, Step::PushLayer(Box::new(Layer { area, mask: None, opacity: u8::MAX, extent: area })));
        made.push(Step::PopLayer);
    }
    Ok(made)
}

/// 覚えた塗り `command` を `replay` に置く命令。描く物が無ければ `None`。
///
/// # 契約
/// - 拒む: ずれと描く先の変換の両方があれば `UnmeasuredList`、遠すぎる置き方
/// - 後: 覚えた変換、ずれ、描く先の変換の順に合わせて塗る。Clear は描ける範囲を色で置き換える @test(sake_d2d1_core::lists::tests::commands_replay_where_they_were_drawn) @test(sake::guests d2dlist::the_default_host_matches_windows)
pub fn placed(command: &Command, replay: Replay) -> Result<Option<Step>, D2d1Case> {
    let Replay { canvas, offset } = replay;
    let outer = match offset {
        Some([x, y]) => {
            if canvas.world != IDENTITY {
                return Err(D2d1Case::UnmeasuredList);
            }
            [Real::ONE, Real::ZERO, Real::ZERO, Real::ONE, x, y]
        }
        None => canvas.world,
    };
    let world = product(command.world, outer);
    let drawn = Canvas { world, matrix: device(world, [DPI; 2]), smooth: command.smooth, ..canvas };
    let placed: Option<Placed> = match &command.shape {
        Shape::Rect(rect) => drawn.place(*rect).map_err(D2d1Case::from)?,
        Shape::Figure(figure) => drawn.shape(figure).map_err(D2d1Case::from)?,
        Shape::Whole => return Ok(Some(Step::Clear(command.color, canvas.area))),
    };
    Ok(placed.map(|placed| Step::Fill(placed, Box::new(Source::Solid(command.color)))))
}
