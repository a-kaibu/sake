//! 試験の世界: 覚えた並びと、頼みに順に答える gdi32 の代わり。

use sake_gdi32_core::dc::Hgdi;
use sake_gdi32_core::strip::Grain;
use sake_gdi32_core::surface::Depth;
use sake_ordered::{BTreeMap, BTreeSet};
use sake_winapi::guest::Guest;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::ink::{Cmd, Glyph, Request, Shape, Survey, Told};
use super::{List, Lists};
use crate::pixels::CLR_NONE;

/// 始めの並びのハンドル。
pub const HANDLE: u32 = 0x10;
/// 作るビットマップの始めのハンドル。
const FIRST_MADE: u32 = 1000;

/// 試験の世界。
pub struct World {
    pub memory: BTreeMap<u32, u8>,
    pub lists: BTreeMap<u32, List>,
    pub destroyed: BTreeSet<u32>,
    pub bench: [i32; 2],
    /// アイコンを作ったことがあるか。
    pub extracted: bool,
    system: BTreeMap<u32, u32>,
    /// 尋ねられた手順 (頼みごと)。
    pub ran: Vec<Vec<Cmd>>,
    /// ビットマップの形を尋ねたときの答え。
    pub shape: Shape,
    /// 描く前に尋ねたときの答え。
    pub survey: Survey,
    /// アイコンを尋ねたときの答え。
    pub glyph: Option<Glyph>,
    made: u32,
}

impl Default for World {
    fn default() -> Self {
        Self {
            memory: BTreeMap::default(),
            lists: BTreeMap::default(),
            destroyed: BTreeSet::default(),
            bench: [0, 0],
            extracted: false,
            system: BTreeMap::default(),
            ran: Vec::new(),
            shape: Shape { size: sake_geom::Size { width: 0, height: 0 }, depth: Depth::Rgb32 },
            survey: Survey { image: sake_geom::Size { width: 0, height: 0 }, mask: sake_geom::Size { width: 0, height: 0 }, holds: false, highlight: 0 },
            glyph: None,
            made: FIRST_MADE,
        }
    }
}

impl World {
    /// 借りるもの。
    pub fn view(&mut self) -> Lists<'_> {
        Lists { guest: Guest::sole(&mut self.memory), lists: &mut self.lists, destroyed: &mut self.destroyed, bench: &mut self.bench, extracted: &mut self.extracted, system: &mut self.system }
    }

    /// 頼みに答える。
    fn answer(&mut self, request: Request) -> Told {
        match request {
            Request::Run { commands, .. } => {
                let mut made = Vec::new();
                for command in &commands {
                    if matches!(command, Cmd::Make { .. } | Cmd::Color { .. } | Cmd::Monochrome { .. }) {
                        made.push(Hgdi(self.made));
                        self.made = self.made.saturating_add(1);
                    }
                }
                self.ran.push(commands);
                Told::Ran(made)
            }
            Request::Faces { commands, .. } => {
                self.ran.push(commands);
                Told::Made(HANDLE)
            }
            Request::Probe { .. } => Told::Shape(self.shape),
            Request::Survey { .. } => Told::Surveyed(self.survey),
            Request::Insert(list) => {
                self.lists.insert(HANDLE, list);
                Told::Handle(HANDLE)
            }
            Request::Icon { .. } => Told::Icon(self.glyph.take()),
            Request::Pixels { area, .. } => Told::Pixels((0..area[2].saturating_mul(area[3])).map(|_| Some(0)).collect()),
        }
    }

    /// 処理を終わりまで進める。
    ///
    /// # Errors
    ///
    /// 処理の拒むもの。
    pub fn drive<O>(&mut self, args: O::Args) -> Result<Answer, Halt>
    where
        O: for<'a> Operation<State<'a> = Lists<'a>, Ask = Request>,
    {
        let mut step = O::start(self.view(), args)?;
        loop {
            match step {
                Step::Done(answer) => return Ok(answer),
                Step::Ask(request, next) => {
                    let told = self.answer(request);
                    step = O::resume(self.view(), next, told)?;
                }
            }
        }
    }

    /// 手順の中で作ったビットマップのうち、消していないものの番号。
    pub fn kept(commands: &[Cmd]) -> Vec<usize> {
        let made = commands.iter().filter(|command| matches!(command, Cmd::Make { .. } | Cmd::Color { .. } | Cmd::Monochrome { .. })).count();
        (0..made).filter(|at| !commands.contains(&Cmd::Delete(super::ink::Bitmap::Made(*at)))).collect()
    }
}

/// 画像 `count` 枚の、16 の大きさで背景の色の無い、帯を持つ並び。
pub fn listed(count: u32, grain: Grain, mask: bool) -> List {
    List { size: [16, 16], count, capacity: count.saturating_add(2), grow: 3, grain, background: CLR_NONE, image: Hgdi(1), mask: mask.then_some(Hgdi(2)), untouched: false, overlays: BTreeMap::new(), blend: None }
}
