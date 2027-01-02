//! XKB の名前の表。Xvfb の `XkbGetNames` の答える値。


/// キーの番号 8 からの名前。
pub(crate) const KEY_NAMES: [[u8; 4]; 248] = [
    *b"\x00\x00\x00\x00", *b"ESC\x00", *b"AE01", *b"AE02", *b"AE03", *b"AE04", *b"AE05", *b"AE06",
    *b"AE07", *b"AE08", *b"AE09", *b"AE10", *b"AE11", *b"AE12", *b"BKSP", *b"TAB\x00",
    *b"AD01", *b"AD02", *b"AD03", *b"AD04", *b"AD05", *b"AD06", *b"AD07", *b"AD08",
    *b"AD09", *b"AD10", *b"AD11", *b"AD12", *b"RTRN", *b"LCTL", *b"AC01", *b"AC02",
    *b"AC03", *b"AC04", *b"AC05", *b"AC06", *b"AC07", *b"AC08", *b"AC09", *b"AC10",
    *b"AC11", *b"TLDE", *b"LFSH", *b"BKSL", *b"AB01", *b"AB02", *b"AB03", *b"AB04",
    *b"AB05", *b"AB06", *b"AB07", *b"AB08", *b"AB09", *b"AB10", *b"RTSH", *b"KPMU",
    *b"LALT", *b"SPCE", *b"CAPS", *b"FK01", *b"FK02", *b"FK03", *b"FK04", *b"FK05",
    *b"FK06", *b"FK07", *b"FK08", *b"FK09", *b"FK10", *b"NMLK", *b"SCLK", *b"KP7\x00",
    *b"KP8\x00", *b"KP9\x00", *b"KPSU", *b"KP4\x00", *b"KP5\x00", *b"KP6\x00", *b"KPAD", *b"KP1\x00",
    *b"KP2\x00", *b"KP3\x00", *b"KP0\x00", *b"KPDL", *b"LVL3", *b"\x00\x00\x00\x00", *b"LSGT", *b"FK11",
    *b"FK12", *b"AB11", *b"KATA", *b"HIRA", *b"HENK", *b"HKTG", *b"MUHE", *b"JPCM",
    *b"KPEN", *b"RCTL", *b"KPDV", *b"PRSC", *b"RALT", *b"LNFD", *b"HOME", *b"UP\x00\x00",
    *b"PGUP", *b"LEFT", *b"RGHT", *b"END\x00", *b"DOWN", *b"PGDN", *b"INS\x00", *b"DELE",
    *b"I120", *b"MUTE", *b"VOL-", *b"VOL+", *b"POWR", *b"KPEQ", *b"I126", *b"PAUS",
    *b"I128", *b"I129", *b"HNGL", *b"HJCV", *b"AE13", *b"LWIN", *b"RWIN", *b"COMP",
    *b"STOP", *b"AGAI", *b"PROP", *b"UNDO", *b"FRNT", *b"COPY", *b"OPEN", *b"PAST",
    *b"FIND", *b"CUT\x00", *b"HELP", *b"I147", *b"I148", *b"I149", *b"I150", *b"I151",
    *b"I152", *b"I153", *b"I154", *b"I155", *b"I156", *b"I157", *b"I158", *b"I159",
    *b"I160", *b"I161", *b"I162", *b"I163", *b"I164", *b"I165", *b"I166", *b"I167",
    *b"I168", *b"I169", *b"I170", *b"I171", *b"I172", *b"I173", *b"I174", *b"I175",
    *b"I176", *b"I177", *b"I178", *b"I179", *b"I180", *b"I181", *b"I182", *b"I183",
    *b"I184", *b"I185", *b"I186", *b"I187", *b"I188", *b"I189", *b"I190", *b"FK13",
    *b"FK14", *b"FK15", *b"FK16", *b"FK17", *b"FK18", *b"FK19", *b"FK20", *b"FK21",
    *b"FK22", *b"FK23", *b"FK24", *b"LVL5", *b"ALT\x00", *b"META", *b"SUPR", *b"HYPR",
    *b"I208", *b"I209", *b"I210", *b"I211", *b"I212", *b"I213", *b"I214", *b"I215",
    *b"I216", *b"I217", *b"I218", *b"I219", *b"I220", *b"I221", *b"I222", *b"I223",
    *b"I224", *b"I225", *b"I226", *b"I227", *b"I228", *b"I229", *b"I230", *b"I231",
    *b"I232", *b"I233", *b"I234", *b"I235", *b"I236", *b"I237", *b"I238", *b"I239",
    *b"I240", *b"I241", *b"I242", *b"I243", *b"I244", *b"I245", *b"I246", *b"I247",
    *b"I248", *b"I249", *b"I250", *b"I251", *b"I252", *b"I253", *b"I254", *b"I255",
];

/// 別名と本当の名前。
pub(crate) const KEY_ALIASES: [([u8; 4], [u8; 4]); 73] = [
    (*b"BKSL", *b"AC12"), (*b"RALT", *b"ALGR"), (*b"COMP", *b"MENU"), (*b"TLDE", *b"HZTG"),
    (*b"LWIN", *b"LMTA"), (*b"RWIN", *b"RMTA"), (*b"I235", *b"OUTP"), (*b"I236", *b"KITG"),
    (*b"I237", *b"KIDN"), (*b"I238", *b"KIUP"), (*b"MUTE", *b"I121"), (*b"VOL-", *b"I122"),
    (*b"VOL+", *b"I123"), (*b"POWR", *b"I124"), (*b"KPEQ", *b"I125"), (*b"PAUS", *b"I127"),
    (*b"HNGL", *b"I130"), (*b"HJCV", *b"I131"), (*b"AE13", *b"I132"), (*b"LWIN", *b"I133"),
    (*b"RWIN", *b"I134"), (*b"COMP", *b"I135"), (*b"STOP", *b"I136"), (*b"AGAI", *b"I137"),
    (*b"PROP", *b"I138"), (*b"UNDO", *b"I139"), (*b"FRNT", *b"I140"), (*b"COPY", *b"I141"),
    (*b"OPEN", *b"I142"), (*b"PAST", *b"I143"), (*b"FIND", *b"I144"), (*b"CUT\x00", *b"I145"),
    (*b"HELP", *b"I146"), (*b"FK13", *b"I191"), (*b"FK14", *b"I192"), (*b"FK15", *b"I193"),
    (*b"FK16", *b"I194"), (*b"FK17", *b"I195"), (*b"FK18", *b"I196"), (*b"FK19", *b"I197"),
    (*b"FK20", *b"I198"), (*b"FK21", *b"I199"), (*b"FK22", *b"I200"), (*b"FK23", *b"I201"),
    (*b"FK24", *b"I202"), (*b"LVL5", *b"MDSW"), (*b"I129", *b"KPPT"), (*b"AD01", *b"LatQ"),
    (*b"AD02", *b"LatW"), (*b"AD03", *b"LatE"), (*b"AD04", *b"LatR"), (*b"AD05", *b"LatT"),
    (*b"AD06", *b"LatY"), (*b"AD07", *b"LatU"), (*b"AD08", *b"LatI"), (*b"AD09", *b"LatO"),
    (*b"AD10", *b"LatP"), (*b"AC01", *b"LatA"), (*b"AC02", *b"LatS"), (*b"AC03", *b"LatD"),
    (*b"AC04", *b"LatF"), (*b"AC05", *b"LatG"), (*b"AC06", *b"LatH"), (*b"AC07", *b"LatJ"),
    (*b"AC08", *b"LatK"), (*b"AC09", *b"LatL"), (*b"AB01", *b"LatZ"), (*b"AB02", *b"LatX"),
    (*b"AB03", *b"LatC"), (*b"AB04", *b"LatV"), (*b"AB05", *b"LatB"), (*b"AB06", *b"LatN"),
    (*b"AB07", *b"LatM"),
];

/// キーの番号・形・記号・物理の記号・型・対応表の名前の atom。
pub(crate) const COMPONENT_NAMES: [u32; 6] = [132, 197, 182, 182, 133, 133];

/// 表示灯の番号と名前の atom。
pub(crate) const INDICATOR_NAMES: [(u8, u32); 14] = [(0, 184), (1, 185), (2, 186), (3, 187), (4, 188), (5, 189), (6, 190), (7, 191), (8, 89), (9, 192), (10, 193), (11, 194), (12, 195), (13, 196)];

/// 仮の修飾の番号と名前の atom。
pub(crate) const VIRTUAL_MODIFIER_NAMES: [(u8, u32); 8] = [(0, 124), (1, 125), (2, 126), (3, 127), (4, 128), (5, 129), (6, 130), (7, 131)];

/// 群の番号と名前の atom。
pub(crate) const GROUP_NAMES: [(u8, u32); 1] = [(0, 183)];
