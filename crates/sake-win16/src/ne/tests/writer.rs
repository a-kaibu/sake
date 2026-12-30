//! `Image` を NE のファイルに書く、試験の書き手。

use super::super::*;

/// 書き出すファイルの、組み立て途中のバイト。
#[derive(Default)]
pub(super) struct Bytes(Vec<u8>);

impl Bytes {
    pub(super) fn byte(&mut self, value: u8) {
        self.0.push(value);
    }
    pub(super) fn word(&mut self, value: u16) {
        self.0.extend(value.to_le_bytes());
    }
    pub(super) fn text(&mut self, text: &[u8]) {
        self.byte(u8::try_from(text.len()).unwrap());
        self.0.extend(text);
    }
    pub(super) fn len(&self) -> u16 {
        u16::try_from(self.0.len()).unwrap()
    }
}

/// 書き出した表を繋ぐ区画の幅 (16 バイト)。
pub(super) const SHIFT: u16 = 4;

pub(super) fn number(at: usize) -> u16 {
    u16::try_from(at).unwrap()
}

/// 足した大きさ。試験でも桁あふれは panic にする。
pub(super) fn sum<const N: usize>(parts: [usize; N]) -> usize {
    parts.into_iter().reduce(|all, part| all.checked_add(part).unwrap()).unwrap()
}

/// 立っていれば `bit`。
pub(super) const fn flag(on: bool, bit: u16) -> u16 {
    if on { bit } else { 0 }
}

/// 升 `cells` 個の、`size` バイトずつの大きさ。
pub(super) fn times(cells: usize, size: usize) -> usize {
    cells.checked_mul(size).unwrap()
}

pub(super) fn kind_flags(segment: &Segment) -> u16 {
    let kind = match segment.kind {
        Kind::Code { execute_only } => flag(execute_only, 0x80),
        Kind::Data { read_only } => 1 | flag(read_only, 0x80),
    };
    kind | flag(segment.moveable, 0x10) | flag(segment.preload, 0x40) | flag(segment.discardable, 0x1000) | flag(!segment.relocations.is_empty(), 0x100)
}

/// import する名前の表に名前を足し、その位置を返す。
pub(super) fn import(table: &mut Bytes, name: &Name) -> u16 {
    let at = table.len();
    table.text(name.bytes());
    at
}

pub(super) fn relocation_row(out: &mut Bytes, imports: &mut Bytes, relocation: &Relocation) {
    out.byte(match relocation.source {
        Source::LowByte => 0,
        Source::Segment => 2,
        Source::Far => 3,
        Source::Offset => 5,
    });
    let (kind, first, second) = match &relocation.target {
        Target::Internal(far) => (0, u16::from(far.segment.get()), far.offset),
        Target::Entry(ordinal) => (0, 0xFF, *ordinal),
        Target::Ordinal { module, ordinal } => (1, number(sum([*module, 1])), *ordinal),
        Target::Named { module, name } => (2, number(sum([*module, 1])), import(imports, name)),
        Target::Coprocessor(kind) => {
            let all = [Coprocessor::Ds, Coprocessor::Ss, Coprocessor::Cs, Coprocessor::Es, Coprocessor::Plain, Coprocessor::Wait];
            (3, number(sum([all.iter().position(|one| one == kind).unwrap(), 1])), 0)
        }
    };
    out.byte(if relocation.additive { kind | 4 } else { kind });
    out.word(relocation.sites[0]);
    out.word(first);
    out.word(second);
}

pub(super) fn entry_table(entries: &Entries) -> Bytes {
    let mut out = Bytes::default();
    for ordinal in 1..=number(entries.count()) {
        out.byte(1);
        let Some(entry) = entries.get(ordinal) else {
            out.byte(0);
            continue;
        };
        let flags = u8::from(entry.exported) | if entry.shared_data { 2 } else { 0 };
        match entry.place {
            Place::Fixed(far) => {
                out.byte(far.segment.get());
                out.byte(flags);
                out.word(far.offset);
            }
            Place::Moveable(far) => {
                out.byte(0xFF);
                out.byte(flags);
                out.word(0x3FCD);
                out.byte(far.segment.get());
                out.word(far.offset);
            }
            Place::Constant(value) => {
                out.byte(0xFE);
                out.byte(flags);
                out.word(value);
            }
        }
    }
    out.byte(0);
    out
}

/// 資源の表 (種類ごとに一行ずつ) と、その名前。
pub(super) fn resource_table(listed: &[Resource]) -> Bytes {
    let mut resources = Bytes::default();
    resources.word(SHIFT);
    let names_at = sum([2, times(listed.len(), 20), 2]);
    let mut resource_names = Bytes::default();
    let mut id = |id: &Id| match id {
        Id::Number(value) => value | 0x8000,
        Id::Name(name) => {
            let at = number(sum([names_at, resource_names.0.len()]));
            resource_names.text(name.bytes());
            at
        }
    };
    for resource in listed {
        resources.word(id(&resource.kind));
        resources.word(1);
        resources.0.extend([0; 4]);
        resources.word(number(resource.start >> SHIFT));
        resources.word(number(resource.len >> SHIFT));
        resources.word(resource.flags);
        resources.word(id(&resource.name));
        resources.0.extend([0; 4]);
    }
    resources.word(0);
    resources.0.extend(resource_names.0);
    resources
}

/// イメージを NE のファイルに書く。残る名前は初めの `resident` 行、残りは残らない名前の表へ書く。
pub(super) fn write(image: &Image, resident: usize) -> Vec<u8> {
    let mut imports = Bytes::default();
    imports.byte(0);
    let modules: Vec<u16> = image.modules.iter().map(|name| import(&mut imports, name)).collect();

    // 内容 (セグメントと再配置)。区画の番号は、頭 (0x4000 バイト) の後ろから数える。
    const HEAD: usize = 0x4000;
    let mut data = Bytes::default();
    let mut rows = Bytes::default();
    let align = |data: &mut Bytes| while !data.0.len().is_multiple_of(16) { data.byte(0xEE) };
    for segment in &image.segments {
        align(&mut data);
        // 後ろの 0 はファイルに書かない。全て 0 なら、内容の無いセグメントにする (再配置があれば書く)。
        let used = segment.contents.iter().rposition(|byte| *byte != 0).map_or(0, |at| sum([at, 1]));
        let used = if segment.relocations.is_empty() { used } else { used.max(1) };
        rows.word(if used == 0 { 0 } else { number(sum([HEAD, data.0.len()]) >> SHIFT) });
        rows.word(number(used & 0xFFFF));
        rows.word(kind_flags(segment));
        rows.word(number(segment.contents.len() & 0xFFFF));
        data.0.extend(&segment.contents[..used]);
        if !segment.relocations.is_empty() {
            data.word(number(segment.relocations.len()));
            for relocation in &segment.relocations {
                relocation_row(&mut data, &mut imports, relocation);
            }
        }
    }

    let resources = resource_table(&image.resources);
    let listed = |first: &[u8], rows: &[(Name, u16)]| {
        let mut out = Bytes::default();
        out.text(first);
        out.word(0);
        for (name, ordinal) in rows {
            out.text(name.bytes());
            out.word(*ordinal);
        }
        out.byte(0);
        out
    };
    let (kept, left) = image.names.rows().split_at(resident);
    let (kept, left) = (listed(image.module.bytes(), kept), listed(b"about", left));
    let entries = entry_table(&image.entries);

    // 表の並び: セグメント、資源、残る名前、モジュール、import する名前、入口、残らない名前。
    let segment_at = 0x40_usize;
    let resource_at = sum([segment_at, rows.0.len()]);
    let resident_at = sum([resource_at, if image.resources.is_empty() { 0 } else { resources.0.len() }]);
    let module_at = sum([resident_at, kept.0.len()]);
    let import_at = sum([module_at, times(modules.len(), 2)]);
    let entry_at = sum([import_at, imports.0.len()]);
    let nonresident_at = sum([0x40, entry_at, entries.0.len()]);

    let mut out = Bytes(vec![0; 0x40]);
    out.0[..2].copy_from_slice(b"MZ");
    out.0[0x3C] = 0x40;
    out.0.extend(b"NE\x05\x0A");
    out.word(number(entry_at));
    out.word(entries.len());
    out.0.extend([1, 2, 3, 4]);
    let (auto_flag, auto_number) = match image.auto_data {
        AutoData::None => (0, 0),
        AutoData::Single(number) => (1, u16::from(number.get())),
        AutoData::Multiple(number) => (2, u16::from(number.get())),
    };
    out.word(auto_flag | flag(image.library, 0x8000) | 0x0300);
    out.word(auto_number);
    out.word(image.heap);
    out.word(image.stack_size);
    let far = |place: Option<Far>| place.map_or((0, 0), |far| (far.offset, u16::from(far.segment.get())));
    let (ip, cs) = far(image.start);
    let (sp, ss) = match image.stack {
        Stack::None => (0, 0),
        Stack::AfterData => (0, auto_number),
        Stack::At(place) => far(Some(place)),
    };
    for value in [ip, cs, sp, ss, number(image.segments.len()), number(modules.len()), left.len(), number(segment_at), number(resource_at), number(resident_at), number(module_at), number(import_at)] {
        out.word(value);
    }
    out.0.extend(u32::from(number(nonresident_at)).to_le_bytes());
    out.word(0);
    out.word(SHIFT);
    out.word(0);
    out.byte(2);
    out.0.extend([0; 7]);
    out.byte(image.expected.minor);
    out.byte(image.expected.major);
    assert_eq!(out.0.len(), 0x80);
    out.0.extend(rows.0);
    if !image.resources.is_empty() {
        out.0.extend(resources.0);
    }
    out.0.extend(kept.0);
    for module in modules {
        out.word(module);
    }
    for table in [imports, entries, left] {
        out.0.extend(table.0);
    }
    assert!(out.0.len() <= HEAD, "表が頭に収まらない: {}", out.0.len());
    out.0.resize(HEAD, 0);
    out.0.extend(data.0);
    out.0
}
