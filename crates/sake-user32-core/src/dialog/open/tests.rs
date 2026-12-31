use proptest::prelude::*;

use super::*;

/// 様式 `style`、項目もメニューもクラスも題名も無い DLGTEMPLATE。
fn template_bytes(style: u32) -> Vec<u8> {
    let mut bytes = style.to_le_bytes().to_vec();
    bytes.extend_from_slice(&[0; 4]);
    // 項目の数、x、y、cx、cy、メニュー、クラス、題名。
    for word in [0u16, 0, 0, 100, 50, 0, 0, 0] {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    bytes
}

const ROWS: [Row; 8] = [Row::BoxA, Row::BoxW, Row::BoxIndirectA, Row::BoxIndirectW, Row::CreateA, Row::CreateW, Row::CreateIndirectA, Row::CreateIndirectW];

#[test]
fn the_name_decides_the_opening() {
    for row in ROWS {
        let name = row.name();
        assert_eq!(row.wide(), name.ends_with('W'), "{name}");
        assert_eq!(row.mode() == Mode::Modal, name.starts_with("DialogBox"), "{name}");
        assert_eq!(row.missing(), if name.starts_with("DialogBox") { u32::MAX } else { 0 }, "{name}");
    }
}

fn given(row: Row) -> Given {
    Given { row, instance: 0x40_0000, owner: Hwnd(0), dlgproc: 0x40_1000, param: 7, width: sake_winapi::word::Word::Narrow }
}

/// テンプレートの `style` の箱を持ち主 `owner` で開くまでの頼みと結果。
fn open(row: Row, style: u32, owner: Option<Hwnd>) -> Result<Opening, Halt> {
    let bytes = template_bytes(style);
    let Step::Ask(ask, next) = parsed(given(row), &bytes)? else { panic!("持ち主を問わない") };
    assert_eq!(matches!(ask, OpenAsk::Parent { .. }), style & WS_CHILD != 0);
    let Step::Ask(OpenAsk::Create(opening), _) = resumed(next, OpenReply::Owner(owner))? else { panic!("作るのを頼まない") };
    Ok(*opening)
}

proptest! {
    #[test]
    fn a_plain_box_carries_the_callers_words(row in prop::sample::select(ROWS.to_vec()), owned in any::<bool>()) {
        // WS_POPUP と WS_CAPTION。
        let owner = owned.then_some(Hwnd(5));
        let opening = open(row, 0x80C0_0000, owner).map_err(|halt| TestCaseError::fail(format!("{halt:?}")))?;
        prop_assert_eq!(opening.owner, owner);
        prop_assert_eq!(opening.mode, row.mode());
        prop_assert_eq!(opening.wide, row.wide());
        prop_assert_eq!((opening.instance, opening.dlgproc, opening.param), (0x40_0000, 0x40_1000, 7));
    }

    #[test]
    fn a_visible_owned_modeless_box_is_refused(row in prop::sample::select(ROWS.to_vec())) {
        let outcome = open(row, 0x90C0_0000, Some(Hwnd(5)));
        prop_assert_eq!(outcome.is_err(), row.mode() == Mode::Modeless);
    }
}

#[test]
fn a_broken_template_is_refused() {
    assert!(matches!(parsed(given(Row::BoxA), &[0; 3]), Err(Halt::Refused(_))));
}
