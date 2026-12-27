//! ダイアログのテンプレートの解釈の試験: 符号化との往復 (性質試験)、体験版の STARTDLG、知らないクラスの番号。

use proptest::prelude::*;

use super::{DS_SETFONT, Font, Form, Item, ItemClass, Name, Styles, Template, TemplateError, DlgRect, bar_edge, framing, parse};

/// 体験版 206195984562 (WinRAR の自己解凍書庫) の RT_DIALOG STARTDLG (言語 1041) の 448 バイト。
const STARTDLG: [&str; 14] = [
    "c008ca90000000000a001b002f005b01e00000000000570069006e0052004100",
    "52002000ea81f15de389cd51f866ab5e000009002dff33ff200030ffb430b730",
    "c330af30000000000e08005000000000060009003d00ba006900ffff82000000",
    "0000000000000250000000004b00930054000800ffffffff8200a430f330b930",
    "c830fc30eb30485128002600440029000000000042002150000000004b009d00",
    "c40018006500ffff8500000000000000000001500000000016019c003c000e00",
    "6600ffff8000c253677128002600570029002e002e002e000000000044000150",
    "000000004b000900080183006700ffff81000000000000000000025000000000",
    "4b00af0054000800ffffffff820032904c88b672c16c00000000000001008050",
    "000000004b00b90008010a0068006d007300630074006c0073005f0070007200",
    "6f00670072006500730073003300320000000000000000001000005000000000",
    "0000c9005d010100ffffffff82000000000000000100015000000000d300cf00",
    "3c000e000100ffff8000a430f330b930c830fc30eb3000000000000000000150",
    "000000001601cf003c000e000200ffff8000ad30e330f330bb30eb3000000000",
];

fn hex(lines: &[&str]) -> Vec<u8> {
    let text: String = lines.concat();
    text.as_bytes().as_chunks::<2>().0.iter().map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap()).collect()
}

fn readable(units: &[u16]) -> String {
    units.iter().map(|&unit| char::from_u32(u32::from(unit)).unwrap()).collect()
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

fn put_name(out: &mut Vec<u8>, name: Option<&Name>) {
    match name {
        None => out.extend_from_slice(&[0, 0]),
        Some(Name::Id(id)) => {
            out.extend_from_slice(&0xFFFFu16.to_le_bytes());
            out.extend_from_slice(&id.to_le_bytes());
        }
        Some(Name::Text(text)) => {
            for unit in text {
                out.extend_from_slice(&unit.to_le_bytes());
            }
            out.extend_from_slice(&[0, 0]);
        }
    }
}

fn put_units(out: &mut Vec<u8>, units: DlgRect) {
    for value in [units.x, units.y, units.cx, units.cy] {
        out.extend_from_slice(&value.to_le_bytes());
    }
}

/// 試験の符号化 (Windows の資源のコンパイラと同じ並び)。
fn encode(template: &Template) -> Vec<u8> {
    let mut out = Vec::new();
    match template.form {
        Form::Plain => {
            out.extend_from_slice(&template.style.to_le_bytes());
            out.extend_from_slice(&template.ex_style.to_le_bytes());
        }
        Form::Extended => {
            out.extend_from_slice(&1u16.to_le_bytes());
            out.extend_from_slice(&0xFFFFu16.to_le_bytes());
            out.extend_from_slice(&template.help_id.to_le_bytes());
            out.extend_from_slice(&template.ex_style.to_le_bytes());
            out.extend_from_slice(&template.style.to_le_bytes());
        }
    }
    out.extend_from_slice(&u16::try_from(template.items.len()).unwrap().to_le_bytes());
    put_units(&mut out, template.units);
    put_name(&mut out, template.menu.as_ref());
    put_name(&mut out, template.class.as_ref());
    put_name(&mut out, Some(&Name::Text(template.title.clone())));
    if let Some(font) = &template.font {
        out.extend_from_slice(&font.points.to_le_bytes());
        if template.form == Form::Extended {
            out.extend_from_slice(&font.weight.unwrap().to_le_bytes());
            out.push(font.italic.unwrap());
            out.push(font.charset.unwrap());
        }
        put_name(&mut out, Some(&Name::Text(font.face.clone())));
    }
    for item in &template.items {
        while out.len() % 4 != 0 {
            out.push(0);
        }
        match template.form {
            Form::Plain => {
                out.extend_from_slice(&item.style.to_le_bytes());
                out.extend_from_slice(&item.ex_style.to_le_bytes());
                put_units(&mut out, item.units);
                out.extend_from_slice(&u16::try_from(item.id).unwrap().to_le_bytes());
            }
            Form::Extended => {
                out.extend_from_slice(&item.help_id.to_le_bytes());
                out.extend_from_slice(&item.ex_style.to_le_bytes());
                out.extend_from_slice(&item.style.to_le_bytes());
                put_units(&mut out, item.units);
                out.extend_from_slice(&item.id.to_le_bytes());
            }
        }
        let class = match &item.class {
            ItemClass::Button => Name::Id(0x80),
            ItemClass::Edit => Name::Id(0x81),
            ItemClass::Static => Name::Id(0x82),
            ItemClass::ListBox => Name::Id(0x83),
            ItemClass::ScrollBar => Name::Id(0x84),
            ItemClass::ComboBox => Name::Id(0x85),
            ItemClass::Named(text) => Name::Text(text.clone()),
        };
        put_name(&mut out, Some(&class));
        put_name(&mut out, Some(&item.text));
        out.extend_from_slice(&u16::try_from(item.data.len()).unwrap().to_le_bytes());
        out.extend_from_slice(&item.data);
    }
    out
}

/// 0 を含まず、名前の欄の印 (0xFFFF) で始まらない UTF-16 の文字列。
fn text() -> impl Strategy<Value = Vec<u16>> {
    prop::collection::vec(1u16..0xFFFF, 1..6)
}

fn name() -> impl Strategy<Value = Name> {
    prop_oneof![any::<u16>().prop_map(Name::Id), text().prop_map(Name::Text)]
}

fn units() -> impl Strategy<Value = DlgRect> {
    (any::<i16>(), any::<i16>(), any::<i16>(), any::<i16>()).prop_map(|(x, y, cx, cy)| DlgRect { x, y, cx, cy })
}

fn class() -> impl Strategy<Value = ItemClass> {
    prop_oneof![
        Just(ItemClass::Button),
        Just(ItemClass::Edit),
        Just(ItemClass::Static),
        Just(ItemClass::ListBox),
        Just(ItemClass::ScrollBar),
        Just(ItemClass::ComboBox),
        text().prop_map(ItemClass::Named),
    ]
}

fn template() -> impl Strategy<Value = Template> {
    let item = (any::<u32>(), any::<u32>(), any::<u32>(), units(), any::<u32>(), class(), prop_oneof![name(), Just(Name::Text(Vec::new()))], prop::collection::vec(any::<u8>(), 0..5));
    (any::<bool>(), any::<u32>(), any::<u32>(), any::<u32>(), units(), prop::option::of(name()), prop::option::of(name()), prop::collection::vec(1u16..0xFFFF, 0..5), any::<bool>(), (any::<u16>(), any::<u16>(), any::<u8>(), any::<u8>(), text()), prop::collection::vec(item, 0..4)).prop_map(
        |(extended, help_id, style, ex_style, units, menu, class, title, with_font, (points, weight, italic, charset, face), items)| {
            let form = if extended { Form::Extended } else { Form::Plain };
            // DLGTEMPLATE の初めの 2 語が 1 と 0xFFFF だと DLGTEMPLATEEX と読める (Windows と同じ)。DLGTEMPLATE ではその様式を作らない。
            let style = if with_font { style | DS_SETFONT } else { style & !DS_SETFONT };
            let style = if form == Form::Plain && style >> 16 == 0xFFFF { style & 0x7FFF_FFFF } else { style };
            let font = with_font.then(|| Font {
                points,
                weight: extended.then_some(weight),
                italic: extended.then_some(italic),
                charset: extended.then_some(charset),
                face,
            });
            let items = items
                .into_iter()
                .map(|(help_id, style, ex_style, units, id, class, text, data)| Item {
                    help_id: if extended { help_id } else { 0 },
                    style,
                    ex_style,
                    units,
                    id: if extended { id } else { id & 0xFFFF },
                    class,
                    text,
                    data,
                })
                .collect();
            Template { form, help_id: if extended { help_id } else { 0 }, style, ex_style, units, menu, class, title, font, items }
        },
    )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// どのテンプレートも、符号化して解釈すると元に戻り、どこで切っても `Truncated` になる (読み過ぎない)。
    #[test]
    fn templates_round_trip_through_the_encoder(template in template()) {
        let bytes = encode(&template);
        prop_assert_eq!(parse(&bytes), Ok(template));
        for len in 0..bytes.len() {
            prop_assert!(matches!(parse(&bytes[..len]), Err(TemplateError::Truncated { .. })), "{len} バイトで切った");
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 乱れた入力でも止まらず、解釈できたら項目の数は頭の語の数。
    #[test]
    fn any_bytes_are_answered(template in template(), flips in prop::collection::vec((any::<prop::sample::Index>(), any::<u8>()), 0..6), noise in prop::collection::vec(any::<u8>(), 0..64)) {
        let mut bytes = encode(&template);
        for (at, value) in flips {
            let at = at.index(bytes.len());
            bytes[at] = value;
        }
        for input in [&bytes, &noise] {
            if let Ok(found) = parse(input) {
                let count = if found.form == Form::Extended { 16 } else { 8 };
                prop_assert_eq!(found.items.len(), usize::from(u16::from_le_bytes([input[count], input[count.saturating_add(1)]])));
            }
        }
    }
}

/// 体験版の STARTDLG: 様式・位置・題名・書体と 10 の項目 (Windows の資源の並び)。
#[test]
fn the_trial_startdlg_template_parses() {
    let bytes = hex(&STARTDLG);
    assert_eq!(bytes.len(), 448);
    let template = parse(&bytes).unwrap();
    assert_eq!(template.form, Form::Plain);
    assert_eq!(template.style, 0x90CA_08C0);
    assert_eq!(template.units, DlgRect { x: 27, y: 47, cx: 347, cy: 224 });
    assert_eq!(template.menu, None);
    assert_eq!(template.class, None);
    assert_eq!(readable(&template.title), "WinRAR 自己解凍書庫");
    assert_eq!(template.font, Some(Font { points: 9, weight: None, italic: None, charset: None, face: wide("ＭＳ Ｐゴシック") }));
    let summary: Vec<(ItemClass, u32, u32, String)> = template
        .items
        .iter()
        .map(|item| {
            let text = match &item.text {
                Name::Text(text) => readable(text),
                Name::Id(id) => format!("#{id}"),
            };
            (item.class.clone(), item.style, item.id, text)
        })
        .collect();
    let want = [
        (ItemClass::Static, 0x5000_080E, 105, ""),
        (ItemClass::Static, 0x5002_0000, 0xFFFF, "インストール先(&D)"),
        (ItemClass::ComboBox, 0x5021_0042, 101, ""),
        (ItemClass::Button, 0x5001_0000, 102, "参照(&W)..."),
        (ItemClass::Edit, 0x5001_0044, 103, ""),
        (ItemClass::Static, 0x5002_0000, 0xFFFF, "進行状況"),
        (ItemClass::Named(wide("msctls_progress32")), 0x5080_0001, 104, ""),
        (ItemClass::Static, 0x5000_0010, 0xFFFF, ""),
        (ItemClass::Button, 0x5001_0001, 1, "インストール"),
        (ItemClass::Button, 0x5001_0000, 2, "キャンセル"),
    ];
    let want: Vec<(ItemClass, u32, u32, String)> = want.into_iter().map(|(class, style, id, text)| (class, style, id, text.to_owned())).collect();
    assert_eq!(summary, want);
    assert_eq!(template.items[0].units, DlgRect { x: 6, y: 9, cx: 61, cy: 186 });
    assert!(template.items.iter().all(|item| item.data.is_empty() && item.ex_style == 0));
    assert_eq!(encode(&template), bytes);
}

/// 項目のクラスの番号は 0x80..=0x85 だけ。他の番号は `ClassOrdinal`、版が 1 でない DLGTEMPLATEEX は `Version`。
#[test]
fn unknown_class_ordinals_are_refused() {
    let item = Item { help_id: 0, style: 0, ex_style: 0, units: DlgRect { x: 0, y: 0, cx: 1, cy: 1 }, id: 1, class: ItemClass::Button, text: Name::Text(Vec::new()), data: Vec::new() };
    let template = Template { form: Form::Plain, help_id: 0, style: 0, ex_style: 0, units: DlgRect { x: 0, y: 0, cx: 1, cy: 1 }, menu: None, class: None, title: Vec::new(), font: None, items: vec![item] };
    let mut bytes = encode(&template);
    let at = bytes.windows(4).position(|window| window == [0xFF, 0xFF, 0x80, 0x00]).unwrap();
    for ordinal in [0x7Fu16, 0x86, 0xFFFF] {
        bytes[at + 2..at + 4].copy_from_slice(&ordinal.to_le_bytes());
        assert_eq!(parse(&bytes), Err(TemplateError::ClassOrdinal(ordinal)));
    }
    let mut extended = template;
    extended.form = Form::Extended;
    let mut bytes = encode(&extended);
    bytes[0] = 2;
    assert_eq!(parse(&bytes), Err(TemplateError::Version(2)));
}

proptest::proptest! {
    /// 枠の様式は、下の語とダイアログの二つの印だけを落とす。
    #[test]
    fn only_the_bits_that_shape_the_frame_are_kept(style: u32, ex_style: u32) {
        let kept = framing(Styles { style, ex_style });
        proptest::prop_assert_eq!(kept.style, style & !0xFFFF);
        proptest::prop_assert_eq!(kept.ex_style | (ex_style & 0x0401), ex_style);
        proptest::prop_assert_eq!(kept.ex_style & 0x0401, 0);
    }

    /// 棒の拡張の様式は二つの縁を外し、版 6 でなければ沈んだ縁一つにする。他の印は変えない。
    #[test]
    fn a_bar_keeps_only_its_own_edge(ex_style: u32, themed: bool) {
        let made = bar_edge(ex_style, themed);
        proptest::prop_assert_eq!(made & 0x0300, 0);
        proptest::prop_assert_eq!(made & 0x0002_0000, if themed { ex_style & 0x0002_0000 } else { 0x0002_0000 });
        proptest::prop_assert_eq!(made & !0x0002_0300, ex_style & !0x0002_0300);
    }
}
