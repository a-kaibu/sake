//! ツールバーの手続きと `CreateToolbarEx` を、ウィンドウ一つと帯の親の模型に当てる。

use sake_winapi::word::Word;
use proptest::prelude::*;
use sake_geom::{Rect, Size};
use sake_ordered::BTreeMap;
use sake_winapi::args::{Hwnd, MessageNumber};
use sake_winapi::guest::Guest;
use sake_winapi::portable::{MessageLparam, MessageWparam};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::{Bar, Bars, Function, Request, Seen, Told, ToolbarProc};
use crate::outside::Library;
use crate::toolbar::Label;

const BAR: Hwnd = Hwnd(1);
const PARENT: Hwnd = Hwnd(2);
/// CREATESTRUCT と TBBUTTON の番地。
const CREATE: u32 = 0x100;
const BUTTONS: u32 = 0x200;
const OUT: u32 = 0x400;
/// ヒープのブロックの始め。
const HEAP: u32 = 0x1000;
/// 記録した様式の、平らでない帯と平らな帯。
const PLAIN: u32 = 0x5000_0000;
const FLAT: u32 = 0x5000_0B00;

const fn style(flat: bool) -> u32 {
    if flat { FLAT } else { PLAIN }
}

#[derive(Default)]
struct World {
    version6: bool,
    style: u32,
    memory: BTreeMap<u32, u8>,
    bars: BTreeMap<u32, Bar>,
    calls: Vec<Function>,
    blocks: Vec<u32>,
    next: u32,
}

impl World {
    fn new(style: u32, version6: bool) -> Self {
        let mut memory = BTreeMap::new();
        for at in 0..HEAP.saturating_mul(2) {
            memory.insert(at, 0);
        }
        for (at, byte) in (CREATE.saturating_add(32)..).zip(style.to_le_bytes()) {
            memory.insert(at, byte);
        }
        Self { version6, style, memory, ..Self::default() }
    }

    fn told(&mut self, request: Request) -> Told {
        match request {
            Request::Seen(_) => Told::Seen(Some(Seen { style: self.style, window: Rect { left: 0, top: 0, right: 100, bottom: 30 }, parent: Some(PARENT) })),
            Request::Client(_) => Told::Client(Some((200, 100))),
            Request::Version6 => Told::Version6(self.version6),
            Request::Restyle { .. } => Told::Restyled(Some((PARENT, self.style))),
            Request::CreateFont | Request::Atom => Told::Value(5),
            Request::Measure { units, .. } => Told::Label(Some(Label { text: units.iter().map(|unit| unit.to_le_bytes()[0]).collect(), size: Size { width: 8, height: 12 } })),
            Request::ImageSize(_) => Told::ImageSize(Some(Size { width: 16, height: 16 })),
            Request::Call(function, _) => {
                self.calls.push(function);
                let value = match function {
                    Function::GetParent => PARENT.0,
                    Function::CreateWindow => BAR.0,
                    Function::BeginPaint => 9,
                    Function::GetControlId => 3,
                    Function::MapPoints => 0x0004_0002,
                    Function::Send | Function::BeginBuffered | Function::DefaultProcedure | Function::SetParent | Function::SetPos | Function::Invalidate | Function::EndPaint | Function::OffsetOrigin | Function::EndBuffered | Function::LoadCursor | Function::SetCursor => 0,
                };
                Told::Value(value)
            }
            Request::DeleteFont(_) | Request::Divider(..) | Request::Face { .. } | Request::Paint { .. } => Told::Done,
            Request::Allocate(bytes) => {
                let block = HEAP.saturating_add(self.next);
                self.next = self.next.saturating_add(bytes);
                self.blocks.push(block);
                Told::Block(Some(block))
            }
            Request::Release(block) => {
                let held = self.blocks.len();
                self.blocks.retain(|taken| *taken != block);
                Told::Freed(self.blocks.len() < held)
            }
        }
    }

    fn send(&mut self, message: u32, wparam: u32, lparam: u32) -> Result<u32, Halt> {
        let args = (BAR, MessageNumber(message), MessageWparam(u64::from(wparam)), MessageLparam(u64::from(lparam)));
        let mut step = ToolbarProc::start(Bars { guest: Guest::sole(&mut self.memory), bars: &mut self.bars, word: Word::Narrow }, args)?;
        loop {
            match step {
                Step::Done(done) => return Ok([0, 1, 2, HEAP, u32::MAX].into_iter().chain(0..0x1_0000).find(|value| done == Answer::new(*value)).unwrap()),
                Step::Ask(request, next) => {
                    let told = self.told(request);
                    step = ToolbarProc::resume(Bars { guest: Guest::sole(&mut self.memory), bars: &mut self.bars, word: Word::Narrow }, next, told)?;
                }
            }
        }
    }

    /// 帯を作って、`count` 個の文字の無いボタンを足す。
    fn filled(style: u32, version6: bool, count: u32) -> Self {
        let mut world = Self::new(style, version6);
        world.send(0x0001, 0, CREATE).unwrap();
        world.send(0x041E, 20, 0).unwrap();
        for index in 0..count {
            let at = BUTTONS.saturating_add(index.saturating_mul(20));
            for (at, byte) in (at.saturating_add(4)..).zip(index.to_le_bytes()) {
                world.memory.insert(at, byte);
            }
            world.memory.insert(at.saturating_add(8), 4);
        }
        assert_eq!(world.send(0x0444, count, BUTTONS).unwrap(), 1);
        world
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn drawing_helpers_live_outside_user32(pick in 0usize..13) {
        let function = [
            Function::CreateWindow, Function::DefaultProcedure, Function::Send, Function::SetPos, Function::Invalidate, Function::BeginPaint, Function::EndPaint,
            Function::GetParent, Function::SetParent, Function::GetControlId, Function::MapPoints, Function::OffsetOrigin, Function::BeginBuffered, Function::EndBuffered, Function::LoadCursor, Function::SetCursor,
        ][pick];
        let outside = matches!(function.name(), "OffsetWindowOrgEx" | "BeginBufferedPaint" | "EndBufferedPaint");
        prop_assert_eq!(function.library() == Library::User32, !outside);
    }

    #[test]
    fn added_buttons_are_counted_and_read_back(count in 0u32..5, flat in any::<bool>()) {
        let mut world = World::filled(style(flat), false, count);
        prop_assert_eq!(world.send(0x0418, 0, 0).unwrap(), count);
        for index in 0..count {
            prop_assert_eq!(world.send(0x0417, index, OUT).unwrap(), 1);
            prop_assert_eq!(world.memory.get(&(OUT + 4)).copied(), Some(index.to_le_bytes()[0]));
            prop_assert_eq!(world.send(0x041D, index, OUT).unwrap(), 1);
        }
        prop_assert!(world.send(0x0417, count, OUT).is_err());
    }

    #[test]
    fn painting_releases_every_block(count in 0u32..4, flat in any::<bool>(), version6 in any::<bool>(), dc in 0u32..2) {
        let mut world = World::filled(style(flat), version6, count);
        world.calls.clear();
        // 版 6 のバッファは BeginBufferedPaint が 0 を返すと断る。
        let painted = world.send(0x000F, dc, 0);
        if version6 && flat {
            prop_assert!(painted.is_err());
            return Ok(());
        }
        prop_assert_eq!(painted.unwrap(), 0);
        prop_assert_eq!(world.blocks.len(), 0);
        prop_assert_eq!(world.calls.first(), Some(&if dc == 0 { Function::BeginPaint } else { Function::GetParent }));
        prop_assert_eq!(world.calls.contains(&Function::EndPaint), dc == 0);
        // 版 5.82 は WM_PAINT では親に塗らせない。
        prop_assert!(!world.calls.contains(&Function::OffsetOrigin));
    }

    #[test]
    fn erasing_asks_the_parent_only_for_a_flat_bar(flat in any::<bool>()) {
        let mut world = World::filled(style(flat), false, 0);
        world.calls.clear();
        prop_assert_eq!(world.send(0x0014, 9, 0).unwrap(), 1);
        prop_assert_eq!(world.calls.contains(&Function::OffsetOrigin), flat);
        prop_assert_eq!(world.blocks.len(), 0);
    }

    #[test]
    fn destroying_forgets_the_bar(count in 0u32..3) {
        let mut world = World::filled(PLAIN, false, count);
        prop_assert_eq!(world.send(0x0082, 0, 0).unwrap(), 0);
        prop_assert!(world.bars.is_empty());
    }
}
