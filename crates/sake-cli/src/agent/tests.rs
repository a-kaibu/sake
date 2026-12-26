use sake_scene::{Element, Id, Kind, Text};

use super::*;

/// 押すと題名の変わるボタンだけの画面。三回押すと終わる。
struct Fake {
    time: Instant,
    pressed: u32,
}

impl Screen for Fake {
    type Ended = u32;

    fn scene(&mut self) -> Scene {
        let element = |id, kind, name: String, reach| Element { id: Id(id), kind, name: Text::from(name.as_str()), reach, focused: false, menu: Vec::new(), children: Vec::new() };
        let button = element(2, Kind::Button { default: false }, "OK".to_owned(), Reach::At(Point { x: 3, y: 4 }));
        let mut window = element(1, Kind::Window, format!("pressed {}", self.pressed), Reach::Inert);
        window.children.push(button);
        Scene::new(vec![window])
    }

    fn now(&self) -> Instant {
        self.time
    }

    fn click(&mut self, on: Press) -> Result<(), String> {
        assert_eq!(on, Press::At(Point { x: 3, y: 4 }));
        self.pressed = self.pressed.saturating_add(1);
        Ok(())
    }

    fn choose(&mut self, _: u32) -> Result<(), String> {
        Err("メニューが無い".to_owned())
    }

    fn type_text(&mut self, _: &[u16]) -> Result<(), String> {
        Err("打つ欄が無い".to_owned())
    }

    fn settle(mut self, until: Instant) -> Result<(Fake, bool), Box<u32>> {
        self.time = self.time.max(until);
        if self.pressed < 3 { Ok((self, true)) } else { Err(Box::new(self.pressed)) }
    }

    fn close(self) {}

    fn ending(ended: &u32) -> String {
        format!("exited {ended}")
    }
}

fn answered(commands: &str) -> (Option<u32>, String) {
    let mut answers = Vec::new();
    let ended = serve(Ok(Fake { time: Instant::ZERO, pressed: 0 }), commands.as_bytes(), &mut answers).unwrap();
    (ended.map(|code| *code), String::from_utf8(answers).unwrap())
}

#[test]
fn commands_are_answered_on_any_screen() {
    let (ended, answers) = answered("click \"OK\"\ntype a\nclick \"NG\"\nquit\nclick \"OK\"\n");
    assert_eq!(ended, None);
    assert!(answers.contains("\"pressed 1\""), "{answers}");
    assert!(!answers.contains("pressed 2"), "{answers}");
    assert!(answers.contains("error: 打つ欄が無い\n.\n"), "{answers}");
    assert!(answers.contains("に合う部品が無い\n.\n"), "{answers}");
}

#[test]
fn the_end_is_reported() {
    let (ended, answers) = answered(&"click \"OK\"\n".repeat(4));
    assert_eq!(ended, Some(3));
    assert!(answers.ends_with("exited 3\n.\n"), "{answers}");
}

#[test]
fn lines_are_read() {
    assert_eq!(parse(" tree "), Ok(Line::Tree));
    assert_eq!(parse("click button \"OK\""), Ok(Line::Click(Selector::Named { role: Some("button".to_owned()), name: "OK".into() })));
    assert_eq!(parse("click #7"), Ok(Line::Click(Selector::Id(sake_scene::Id(7)))));
    assert_eq!(parse("wait 20"), Ok(Line::Wait(millis(20))));
    assert_eq!(parse("type  a b "), Ok(Line::Type(" a b ".encode_utf16().collect())));
    assert!(parse("type あ").is_err());
    assert!(parse("click").is_err());
    assert!(parse("tree x").is_err());
}
