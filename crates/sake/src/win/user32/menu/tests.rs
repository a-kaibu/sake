use super::{Bar, Item, Menu, Target};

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
