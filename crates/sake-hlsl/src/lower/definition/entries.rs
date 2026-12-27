//! 定義の種類と並び。
use super::*;

impl Section {
    /// 型の記録の位置。並びの型は使い回さない。構造体の中 (`inner`) の型の記録は、変数の型の記録と分ける。
    ///
    /// # 契約
    /// - 後: 型の記録の位置。並びの型は使い回さない。構造体の中 (`inner`) の型の記録は、変数の型の記録と分ける @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &Type, bool) -> u32)]
    pub(super) fn kind(&mut self, kind: &Type, inner: bool) -> u32 {
        if let Some(at) = self.known(kind, inner) {
            return at;
        }
        let (element, count) = match kind.as_array() {
            Some((element, count)) => (&**element, count),
            None => (kind, 0),
        };
        let (class, code, rows, columns, name) = self.outline(element);
        let name = match &element.label {
            Label::Own => name,
            Label::Generic => b"<anonymous>".to_vec(),
            Label::Alias(own) => own.to_vec(),
        };
        let name = if self.modern { self.spelling(&name) } else { 0 };
        let mut parts = Vec::new();
        let (mut base, mut shapes, mut listed) = (0, Vec::new(), 0);
        if let Kind::Struct(own) = &element.kind {
            let mut held = 0_usize;
            for one in &own.bases {
                let shape = Kind::Struct(Rc::clone(one)).into();
                let at = self.kind(&shape, true);
                if one.word == "interface" {
                    shapes.push(at);
                } else {
                    base = at;
                    held = one.members().len();
                }
            }
            if !shapes.is_empty() {
                self.rounded_up();
                listed = self.at();
                self.words(&shapes);
            }
            let mut end = 0;
            if base != 0 {
                let name = self.spelling(b"$super");
                parts.push([name, base, 0]);
            }
            for (at, member) in own.members().iter().enumerate() {
                let start = layout::seat(&member.kind, end, self.row);
                end = start.saturating_add(layout::extent(&member.kind, self.row).0);
                if at < held {
                    continue;
                }
                let name = self.spelling(&member.name);
                let kind = self.kind(&member.kind, true);
                parts.push([name, kind, start]);
            }
        }
        let members = if matches!(element.kind, Kind::Struct(_)) { self.tabled(&parts) } else { 0 };
        let held = short(parts.len());
        let mut record = vec![class | (code << 16), rows | (columns << 16), count | (held << 16), members];
        if self.modern {
            record.extend([0, base, short(shapes.len()), listed, name]);
        }
        self.rounded_up();
        let at = self.at();
        self.words(&record);
        self.kinds.push((inner, kind.clone(), at));
        at
    }

    /// `cbuffer` の変数の並び。
    ///
    /// # 契約
    /// - 後: `cbuffer` の変数の並び @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &Buffer) -> u32)]
    pub(super) fn entries(&mut self, buffer: &Buffer) -> u32 {
        self.rounded_up();
        let table = self.at();
        let stride: u32 = if self.modern { 40 } else { 24 };
        for own in &buffer.entries {
            let size = layout::extent(&own.kind, self.row).0;
            self.words(&[0, own.start, size, if own.used { 2 } else { 0 }, 0, 0]);
            if self.modern {
                self.words(&[u32::MAX, 0, u32::MAX, 0]);
            }
        }
        for (number, own) in buffer.entries.iter().enumerate() {
            let at = table.saturating_add(stride.saturating_mul(short(number)));
            let name = self.spelling(&own.name);
            self.patch(at, name);
            let kind = self.kind(&own.kind, false);
            self.patch(at.saturating_add(16), kind);
            if let Some(initial) = &own.initial {
                self.rounded_up();
                let place = self.at();
                self.words(initial);
                self.patch(at.saturating_add(20), place);
            }
        }
        table
    }
}
