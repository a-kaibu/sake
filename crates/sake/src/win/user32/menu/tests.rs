use super::{Bar, Item, MENU_CHARS, Menu, Menus, Target, text_width};
use crate::end::{End, Unsupported};
use crate::win::cases::{Case, User32Case};

/// 幅は Windows 実機で測った表 (guest/menu.golden) の文字だけから足し、表に無い文字のある名前は測っていない幅で
/// 並べずに拒む。
#[test]
fn a_name_with_an_unmeasured_char_is_refused() {
    let measured: Vec<u16> = MENU_CHARS.iter().take(3).map(|&(code, _)| code).collect();
    let sum: i32 = MENU_CHARS.iter().take(3).map(|&(_, advance)| i32::from(advance)).sum();
    assert_eq!(text_width(&measured), Ok(sum));
    let unmeasured = (0..=u16::MAX).find(|unit| MENU_CHARS.binary_search_by_key(unit, |&(code, _)| code).is_err()).unwrap_or(0);
    let mut name = measured;
    name.push(unmeasured);
    assert!(
        matches!(text_width(&name), Err(End::Unsupported(Unsupported::Api { case: Case::User32(User32Case::UnmeasuredCharWidth), .. }))),
        "{:?}",
        text_width(&name)
    );
}

/// GetMenuItemRect が忘れた行を並べ直す旗は、全ての項目を計り、並べ、活性の色の行の 0x800 だけ (Windows 実機
/// guest/killmenu.golden)。測っていない行 (計っていない項目がある、並べていない、非活性の色) は並べ直さずに拒む。
#[test]
fn only_a_measured_active_laid_out_bar_is_relaid() {
    let item = |measured| Item { checked: false, grayed: false, disabled: false, target: Target::Command(1), text: Vec::new(), picture: false, data: 0, measured };
    for laid_out in [false, true] {
        for inactive in [false, true] {
            for measured in [[false, false], [true, false], [false, true], [true, true]] {
                let menu = Menu { items: measured.iter().map(|&m| item(m)).collect(), bar: Bar { laid_out, inactive } };
                let want = (laid_out && !inactive && measured == [true, true]).then_some(0x800);
                assert_eq!(menu.relaid_flags(), want, "laid_out={laid_out} inactive={inactive} measured={measured:?}");
            }
        }
    }
}

/// メニューは自分と、入れ子の下のメニューまでに着き、上のメニューには着かない (SetMenuItemInfoA が輪を作るつなぎを拒む根拠)。
#[test]
fn a_menu_reaches_itself_and_its_submenus() {
    let mut menus = Menus::default();
    let popup = |sub| Menu { items: vec![Item { checked: false, grayed: false, disabled: false, target: Target::Popup(sub), text: Vec::new(), picture: false, data: 0, measured: false }], ..Menu::default() };
    let handles = [Some(Menu::default()), None, None].into_iter().fold(Vec::new(), |mut made: Vec<u32>, menu: Option<Menu>| {
        let menu = menu.unwrap_or_else(|| popup(made.last().copied().unwrap_or(0)));
        made.extend(menus.insert(menu));
        made
    });
    let [low, middle, top] = handles[..] else { panic!("{handles:?}") };
    for (from, reached) in [(low, [true, false, false]), (middle, [true, true, false]), (top, [true, true, true])] {
        assert_eq!([low, middle, top].map(|to| menus.reaches(from, to)), reached, "{from:#x}");
    }
}
