use std::fmt::Write as _;

use proptest::prelude::*;

use super::{Chosen, Effect, Event, Item, Key, MenuId, Menus, Pick, Root, Slot, Spot, Start, Track, Unmeasured};

/// Windows 実機で guest の `menutrack.c` が書いた記録。
const RECORD: &str = include_str!("record.txt");

const BAR: MenuId = MenuId(1);
const FILE: MenuId = MenuId(2);
const HELP: MenuId = MenuId(3);
const CONTEXT: MenuId = MenuId(4);
const MORE: MenuId = MenuId(5);
const NESTED: MenuId = MenuId(6);
const SYSTEM_BAR: MenuId = MenuId(7);
const SYSTEM: MenuId = MenuId(8);

fn command(id: u32, mnemonic: u8) -> Item {
    Item { pick: Pick::Command(id), state: 0, mnemonic: Some(u16::from(mnemonic)) }
}

fn popup(menu: MenuId, mnemonic: u8) -> Item {
    Item { pick: Pick::Popup(menu), state: 0, mnemonic: Some(u16::from(mnemonic)) }
}

const SEPARATOR: Item = Item { pick: Pick::Separator, state: 0, mnemonic: None };

/// 記録を書いたゲストのメニュー。
struct Guest;

impl Menus for Guest {
    fn items(&self, menu: MenuId) -> Vec<Item> {
        match menu {
            BAR => vec![popup(FILE, b'F'), popup(HELP, b'H'), popup(MORE, b'M'), command(205, b'G')],
            FILE => vec![command(101, b'O'), command(102, b'X')],
            HELP => vec![command(103, b'A'), Item { state: 1, ..command(104, b'U') }],
            CONTEXT => vec![Item { mnemonic: None, ..command(101, b'O') }, SEPARATOR, Item { mnemonic: None, ..command(102, b'E') }],
            MORE => vec![command(203, b'F'), popup(NESTED, b'S'), command(204, b'L')],
            NESTED => vec![command(201, b'O'), command(202, b'T')],
            SYSTEM_BAR => vec![Item { pick: Pick::Popup(SYSTEM), state: 0, mnemonic: None }],
            _ => vec![Item { state: 3, ..command(0xF120, b'R') }, command(0xF010, b'M'), command(0xF000, b'S'), command(0xF020, b'N'), command(0xF030, b'X'), SEPARATOR, command(0xF060, b'C')],
        }
    }
}

fn name(menu: Option<MenuId>) -> &'static str {
    match menu {
        None => "null",
        Some(BAR) => "bar",
        Some(FILE) => "file",
        Some(HELP) => "help",
        Some(CONTEXT) => "context",
        Some(MORE) => "more",
        Some(NESTED) => "nested",
        Some(_) => "other",
    }
}

struct Run {
    track: Track,
    lines: Vec<String>,
    return_command: bool,
    popup: bool,
}

impl Run {
    fn begin(root: Root, start: Start, return_command: bool) -> Self {
        let (track, effects) = Track::begin(root, start, &Guest);
        let mut run = Self { track, lines: Vec::new(), return_command, popup: matches!(root, Root::Popup { .. }) };
        run.take(effects).unwrap();
        run
    }

    fn feed(&mut self, event: Event) -> Result<(), Unmeasured> {
        let effects = self.track.step(event, &Guest)?;
        self.take(effects)
    }

    fn message(&mut self, message: u32, wparam: u32, rest: &str) {
        let mut line = String::new();
        write!(line, "msg=0x{message:08x} wparam=0x{wparam:08x}{rest}").unwrap();
        self.lines.push(line);
    }

    fn take(&mut self, effects: Vec<Effect>) -> Result<(), Unmeasured> {
        for effect in effects {
            match effect {
                Effect::EnterLoop { popup } => self.message(0x211, u32::from(popup), ""),
                Effect::ExitLoop { popup } => self.message(0x212, u32::from(popup), ""),
                Effect::ReleaseCapture => self.message(0x215, 0, ""),
                Effect::InitMenu(menu) => self.lines.push(format!("msg=0x00000116 menu={} lparam=0x00000000", name(Some(menu)))),
                Effect::InitPopup { menu, position, system } => {
                    self.lines.push(format!("msg=0x00000117 menu={} lparam=0x{:08x}", name(Some(menu)), (u32::from(system) << 16) | position));
                }
                Effect::Uninit { menu, system } => {
                    self.lines.push(format!("msg=0x00000125 menu={} lparam=0x{:08x}", name(Some(menu)), if system { 0x2000_0000u32 } else { 0 }));
                }
                Effect::Select { param, menu } => self.message(0x11F, param, &format!(" menu={}", name(menu))),
                Effect::MenuChar { param, .. } => self.message(0x120, param, ""),
                Effect::SelectFirst => self.feed(Event::SelectFirst)?,
                Effect::Finish(chosen) => self.finish(chosen),
                Effect::Show(_) | Effect::Hide(_) | Effect::Replay => {}
            }
        }
        Ok(())
    }

    fn finish(&mut self, chosen: Option<Chosen>) {
        if self.popup {
            let result = match chosen {
                Some(chosen) if self.return_command => chosen.id,
                None if self.return_command => 0,
                // TPM_RETURNCMD が無ければ、選んでも取り消しても同じ。
                Some(_) | None => 1,
            };
            self.lines.push(format!("result=0x{result:08x}"));
        }
        if let Some(chosen) = chosen
            && !self.return_command
        {
            self.message(if chosen.system { 0x112 } else { 0x111 }, chosen.id, "");
        }
    }
}

/// 記録の行から、追跡のすることだけを取り出す。
fn told(line: &str, started: bool) -> Option<String> {
    if line.starts_with("result=") {
        return Some(line.to_string());
    }
    let message = line.strip_prefix("msg=0x")?.get(..8)?;
    let wanted = matches!(message, "00000116" | "00000117" | "00000125" | "0000011f" | "00000120" | "00000211" | "00000212" | "00000215" | "00000111") || message == "00000112" && started;
    if !wanted {
        return None;
    }
    let line = match line.find(" capture=") {
        Some(at) => &line[..at],
        None => line,
    };
    Some(line.to_string())
}

fn entry(item: u32) -> Spot {
    Spot::Entry { depth: 0, item }
}

fn events(action: &str) -> Vec<Event> {
    let click = |spot| vec![Event::Press(spot), Event::Release(spot)];
    let action = action.split(" item=").next().unwrap();
    match action {
        "down" => vec![Event::Key(Key::Down)],
        "up" => vec![Event::Key(Key::Up)],
        "left" => vec![Event::Key(Key::Left)],
        "right" => vec![Event::Key(Key::Right)],
        "return" => vec![Event::Key(Key::Enter)],
        "escape" => vec![Event::Key(Key::Escape)],
        "letter x" => vec![Event::Char(u16::from(b'x'))],
        "letter q" => vec![Event::Char(u16::from(b'q'))],
        "letter h" => vec![Event::Char(u16::from(b'h'))],
        "click2 file" | "click gray" | "click more1" => click(entry(1)),
        "hover file0" => vec![Event::Move(entry(0))],
        "hover more1" => vec![Event::Move(entry(1))],
        "hover bar1" => vec![Event::Move(Spot::Bar(Slot::Item(1)))],
        "click bar0" => click(Spot::Bar(Slot::Item(0))),
        "click outside" => vec![Event::Press(Spot::Outside)],
        "wait" => vec![Event::Delay],
        other => panic!("知らない操作: {other}"),
    }
}

/// 記録の一つの場面を同じ操作で動かして、記録と同じことをするか比べる。
fn scenario(title: &str, body: &[&str]) {
    let label = title.split(' ').next().unwrap();
    let bar = Root::Bar { bar: BAR, system: Some(SYSTEM_BAR) };
    let mut run = if label.starts_with("popup.") {
        let flags = !matches!(label, "popup.command" | "popup.cancel");
        Run::begin(Root::Popup { menu: CONTEXT, notify: label != "popup.nonotify" }, Start::Popup, flags)
    } else if label.starts_with("alt.") {
        Run::begin(bar, Start::Alt, false)
    } else {
        let position = match title.split("left=0x").nth(1).unwrap().get(..8).unwrap() {
            "00000008" => 0,
            "00000028" => 1,
            "0000004f" => 2,
            _ => 3,
        };
        let mut run = Run::begin(bar, Start::Click(Slot::Item(position)), false);
        run.feed(Event::Release(Spot::Bar(Slot::Item(position)))).unwrap();
        run
    };
    let mut expected = Vec::new();
    let mut started = false;
    for line in body {
        if let Some(line) = told(line, started) {
            started = true;
            expected.push(line);
        }
        if let Some((_, action)) = line.split_once(" do=") {
            for event in events(action) {
                run.feed(event).unwrap_or_else(|error| panic!("{title}: {error:?}"));
            }
        }
        if *line == "stuck" {
            run.feed(Event::Cancel).unwrap();
        }
    }
    assert_eq!(run.lines, expected, "{title}");
}

#[test]
fn every_recorded_scenario_is_reproduced() {
    let mut sections: Vec<(&str, Vec<&str>)> = Vec::new();
    for line in RECORD.lines() {
        match line.strip_prefix("== ") {
            Some("shown") => {}
            Some(title) => sections.push((title, Vec::new())),
            None => {
                if let Some((_, body)) = sections.last_mut() {
                    body.push(line);
                }
            }
        }
    }
    assert_eq!(sections.len(), 38);
    for (title, body) in sections {
        scenario(title, &body);
    }
}

fn any_slot() -> impl Strategy<Value = Slot> {
    prop_oneof![Just(Slot::System), (0u32..5).prop_map(Slot::Item)]
}

fn any_spot() -> impl Strategy<Value = Spot> {
    prop_oneof![any_slot().prop_map(Spot::Bar), (0usize..3, 0u32..8).prop_map(|(depth, item)| Spot::Entry { depth, item }), Just(Spot::Border), Just(Spot::Outside)]
}

fn any_event() -> impl Strategy<Value = Event> {
    prop_oneof![
        any_spot().prop_map(Event::Press),
        any_spot().prop_map(Event::Release),
        any_spot().prop_map(Event::Move),
        prop_oneof![Just(Key::Up), Just(Key::Down), Just(Key::Left), Just(Key::Right), Just(Key::Enter), Just(Key::Escape)].prop_map(Event::Key),
        any::<u16>().prop_map(Event::Char),
        Just(Event::SelectFirst),
        Just(Event::Delay),
        Just(Event::Cancel),
    ]
}

fn any_start() -> impl Strategy<Value = (Root, Start)> {
    let bar = Root::Bar { bar: BAR, system: Some(SYSTEM_BAR) };
    prop_oneof![any_slot().prop_map(move |slot| (bar, Start::Click(slot))), Just((bar, Start::Alt)), any::<bool>().prop_map(|notify| (Root::Popup { menu: CONTEXT, notify }, Start::Popup))]
}

proptest! {
    /// どの操作の列でも、見せたメニューは閉じたときに全て消え、追跡の終わりは一度だけで、開いた深さはメニューの入れ子を越えない。
    #[test]
    fn every_shown_menu_is_hidden_when_the_tracking_ends((root, start) in any_start(), events in proptest::collection::vec(any_event(), 0..40)) {
        let (mut track, mut effects) = Track::begin(root, start, &Guest);
        let mut shown = Vec::new();
        let mut events = events.into_iter().chain([Event::Cancel]);
        loop {
            let mut finished = false;
            for effect in &effects {
                match effect {
                    Effect::Show(menu) => shown.push(*menu),
                    Effect::Hide(menu) => prop_assert_eq!(shown.pop(), Some(*menu)),
                    Effect::Finish(_) => finished = true,
                    Effect::EnterLoop { .. } | Effect::InitMenu(_) | Effect::InitPopup { .. } | Effect::Uninit { .. } | Effect::Select { .. } | Effect::MenuChar { .. } | Effect::ReleaseCapture | Effect::ExitLoop { .. } | Effect::SelectFirst | Effect::Replay => {}
                }
            }
            prop_assert!(track.levels().count() == shown.len() && shown.len() <= 2);
            if finished {
                prop_assert!(shown.is_empty());
                break;
            }
            let Some(event) = events.next() else {
                return Err(TestCaseError::fail("EndMenu で終わらない"));
            };
            effects = match track.step(event, &Guest) {
                Ok(effects) => effects,
                Err(_unmeasured) => Vec::new(),
            };
        }
    }
}
