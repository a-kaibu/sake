use proptest::prelude::*;

use super::{Asking, BrowserParts, Entry, Filing, Purpose, Request};
use crate::appkit::views::{Refused, Screen};

const PARTS: BrowserParts = BrowserParts { window: 1, content: 2, naming: Some([3, 4]), buttons: [5, 6, 7] };

fn shown(filing: Filing, names: &[(&str, bool)]) -> Screen {
    let mut screen = Screen::default();
    let naming = matches!(filing.purpose, Purpose::Save).then_some([3, 4]);
    screen.open_browser(BrowserParts { naming, ..PARTS }, filing);
    let entries = names.iter().map(|&(name, directory)| Entry { name: name.as_bytes().to_vec(), directory }).collect();
    screen.list(b"/d".to_vec(), entries);
    screen
}

fn pressed(screen: &mut Screen, at: u64) -> Result<(), Refused> {
    let serial = screen.views.get(&at).unwrap().serial;
    screen.press(serial).map(|_| ())
}

fn item(screen: &Screen, name: &str) -> u32 {
    screen.browser.as_ref().unwrap().items.iter().find(|item| item.entry.name == name.as_bytes()).unwrap().serial
}

#[test]
fn a_new_panel_is_as_on_macos() {
    let (save, open) = (Filing::new(Purpose::Save), Filing::new(Purpose::Open));
    let untitled: Vec<u16> = "Untitled".encode_utf16().collect();
    assert_eq!((&save.name, &open.name), (&untitled, &untitled));
    assert!(save.can_create && !open.can_create);
    assert!(open.choosing.files && !open.choosing.directories && !open.choosing.multiple);
}

proptest! {
    #[test]
    fn a_listing_hides_dot_files_and_sorts(names in proptest::collection::btree_set("\\.?[a-z]{1,4}", 0..8)) {
        let listed: Vec<_> = names.iter().rev().map(|name| (name.as_str(), false)).collect();
        let screen = shown(Filing::new(Purpose::Open), &listed);
        let got: Vec<_> = screen.browser.unwrap().items.into_iter().map(|item| (String::from_utf8(item.entry.name).unwrap(), item.picked)).collect();
        let wanted: Vec<_> = names.iter().filter(|name| !name.starts_with('.')).map(|name| (name.clone(), false)).collect();
        prop_assert_eq!(got, wanted);
    }

    /// 名前に拡張子が無ければ初めの種類を足し、許した拡張子はそのまま。別の拡張子は測っていない。
    #[test]
    fn a_save_panel_saves_the_typed_name(stem in "[a-zA-Z]{1,6}", pick in 0..3_usize) {
        let mut filing = Filing::new(Purpose::Save);
        filing.types = vec![b"txt".to_vec(), b"md".to_vec()];
        let (typed, saved) = [(stem.clone(), format!("{stem}.txt")), (format!("{stem}.MD"), format!("{stem}.MD")), (format!("{stem}.png"), String::new())][pick].clone();
        filing.name = typed.encode_utf16().collect();
        let mut screen = shown(filing, &[]);
        prop_assert_eq!(screen.typed_name(), typed.encode_utf16().collect::<Vec<_>>());
        let answer = pressed(&mut screen, 7);
        if saved.is_empty() {
            prop_assert_eq!(answer, Err(Refused::Unmeasured));
        } else {
            let request = screen.take_request();
            let chosen = vec![format!("/d/{saved}").into_bytes()];
            prop_assert_eq!(request, Some(Request::Done { response: 1, chosen }));
            let removed = screen.dismiss_browser();
            prop_assert!(removed.contains(&4) && screen.views.is_empty() && screen.windows.is_empty());
        }
    }

    #[test]
    fn saving_over_a_file_asks_first(replace in any::<bool>()) {
        let mut filing = Filing::new(Purpose::Save);
        filing.name = "a.txt".encode_utf16().collect();
        let mut screen = shown(filing, &[("A.txt", false)]);
        prop_assert_eq!(pressed(&mut screen, 7), Ok(()));
        prop_assert_eq!(screen.take_request(), Some(Request::Ask));
        screen.ask_replace(Asking([8, 9, 10]));
        prop_assert_eq!(pressed(&mut screen, 7), Err(Refused::BehindModal));
        prop_assert_eq!(pressed(&mut screen, if replace { 10 } else { 9 }), Ok(()));
        let wanted = replace.then(|| Request::Done { response: 1, chosen: vec![b"/d/a.txt".to_vec()] });
        prop_assert_eq!(screen.take_request(), wanted);
        prop_assert!(!screen.views.contains_key(&8));
    }

    /// 開くパネルは、選んだものか、ディレクトリを選べるなら開いているディレクトリを返す。
    #[test]
    fn an_open_panel_answers_what_is_picked(multiple in any::<bool>(), directories in any::<bool>()) {
        let mut filing = Filing::new(Purpose::Open);
        filing.choosing.multiple = multiple;
        filing.choosing.directories = directories;
        let mut screen = shown(filing, &[("a", false), ("b", false), ("s", true)]);
        prop_assert_eq!(pressed(&mut screen, 7), if directories { Ok(()) } else { Err(Refused::Disabled) });
        screen.take_request();
        for name in ["a", "b"] {
            let serial = item(&screen, name);
            prop_assert!(screen.press(serial).is_ok());
        }
        prop_assert!(pressed(&mut screen, 7).is_ok());
        let names: &[&str] = if multiple { &["/d/a", "/d/b"] } else { &["/d/b"] };
        let chosen = names.iter().map(|name| name.as_bytes().to_vec()).collect();
        prop_assert_eq!(screen.take_request(), Some(Request::Done { response: 1, chosen }));
        // (選べないディレクトリは一度で、選べるディレクトリは二度押すと中に入る)
        let serial = item(&screen, "s");
        for _ in 0..=usize::from(directories) {
            prop_assert!(screen.press(serial).is_ok());
        }
        prop_assert_eq!(screen.take_request(), Some(Request::Enter(b"/d/s".to_vec())));
        prop_assert!(pressed(&mut screen, 5).is_ok());
        prop_assert_eq!(screen.take_request(), Some(Request::Enter(b"/".to_vec())));
    }
}
