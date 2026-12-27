//! 署名の要素を詰める。
use super::*;

impl Rows {
    /// 型 `kind` の、意味 `semantic` の行を足す。答えは次の番号。意味の名前の無い所があれば、その位置。
    ///
    /// # 契約
    /// - 拒む: 読めない形なら `Err`
    /// - 後: 型 `kind` の、意味 `semantic` の行を足す。答えは次の番号。意味の名前の無い所があれば、その位置 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, &Type, Option<(&Semantic, u32)>, Usage, (Option<usize>, usize, Place)) -> Result<u32, ()>)]
    pub(in crate::lower) fn add(&mut self, kind: &Type, semantic: Option<(&Semantic, u32)>, usage: Usage, seat: (Option<usize>, usize, Place)) -> Result<u32, ()> {
        let (owner, from, place) = seat;
        if semantic.is_some() && self.block.is_none() && kind.innermost().as_struct().is_some() {
            self.block = Some(self.blocks);
            self.blocks = self.blocks.saturating_add(1);
            let made = self.add(kind, semantic, usage, seat);
            self.block = None;
            return made;
        }
        match &kind.kind {
            Kind::Struct(own) => {
                let start = self.all.len();
                let mut at = from;
                let mut next = semantic;
                for member in own.members() {
                    let usage = if member.usage == Usage::default() { usage } else { member.usage };
                    let given = next.or_else(|| member.semantic.as_ref().map(|own| (own, own.number)));
                    let after = self.add(&member.kind, given, usage, (owner, at, place))?;
                    next = next.map(|(name, _)| (name, after));
                    at = at.saturating_add(layout::count(&member.kind));
                }
                if self.block.is_some() && let Some(own) = self.all.get_mut(start) {
                    own.fresh = true;
                }
                Ok(next.map(|(_, index)| index).absent(Absent::Omitted, 0))
            }
            Kind::Array(element, count) => {
                let mut next = semantic;
                let width = layout::count(element);
                let group = self.groups;
                let start = self.all.len();
                for at in 0..*count {
                    let offset = host_len(at).saturating_mul(width);
                    let after = self.add(element, next, usage, (owner, from.saturating_add(offset), place))?;
                    next = next.map(|(name, _)| (name, after));
                }
                if self.block.is_none() && semantic.is_none() || element.as_struct().is_none() {
                    for own in self.all.iter_mut().skip(start) {
                        own.group = group;
                    }
                }
                self.groups = self.groups.max(group).saturating_add(1);
                Ok(next.map(|(_, index)| index).absent(Absent::Omitted, 0))
            }
            Kind::Number(number) => {
                let (name, index) = semantic.ok_or(())?;
                let group = self.groups;
                self.groups = self.groups.saturating_add(1);
                let rows: Vec<Vec<usize>> = match number.shape {
                    Shape::Matrix(rows, columns) => {
                        let at = |row: u8, column: u8| from.saturating_add(usize::from(row.saturating_mul(columns).saturating_add(column)));
                        if layout::rows_first(*number, false) {
                            (0..rows).map(|row| (0..columns).map(|column| at(row, column)).collect()).collect()
                        } else {
                            (0..columns).map(|column| (0..rows).map(|row| at(row, column)).collect()).collect()
                        }
                    }
                    Shape::One | Shape::Vector(_) => vec![(from..from.saturating_add(usize::from(number.shape.size()))).collect()],
                };
                let mut next = index;
                for cells in rows {
                    self.all.push(Element {
                        name: name.stem.clone(),
                        index: next,
                        register: None,
                        first: 0,
                        role: Role::Plain,
                        scalar: number.scalar,
                        mode: mode(usage, number.scalar),
                        cells,
                        owner,
                        group,
                        block: self.block,
                        fresh: false,
                        used: 0,
                        place,
                        mark: name.place,
                        written: name.name.clone(),
                        number: name.number,
                    });
                    next = next.saturating_add(1);
                }
                Ok(next)
            }
            Kind::Void | Kind::Null | Kind::Text | Kind::Object(_) => Ok(semantic.map(|(_, index)| index).absent(Absent::Omitted, 0)),
        }
    }

    /// レジスタを割り当てる。`tight` なら、空いた成分の一番多いレジスタに詰める。
    ///
    /// # 契約
    /// - 後: レジスタを割り当てる。`tight` なら、空いた成分の一番多いレジスタに詰める @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, bool) -> ())]
    pub(in crate::lower) fn seat(&mut self, tight: bool) {
        let mut taken: Vec<Taken> = Vec::new();
        let mut groups: Vec<usize> = Vec::new();
        for own in self.all.iter().filter(|own| own.register.is_none() && own.role.special().is_none()) {
            if !groups.contains(&own.group) {
                groups.push(own.group);
            }
        }
        for group in groups {
            let mut members: Vec<&mut Element> = self.all.iter_mut().filter(|own| own.group == group && own.role.special().is_none()).collect();
            let widest = members.iter().map(|own| own.cells.len()).max().absent(Absent::Empty, 4);
            let room = match members.as_slice() {
                [own, ..] if tight && !own.fresh && (members.len() == 1 || own.block.is_some()) => vacancy(&taken, own, members.len(), widest),
                _ => None,
            };
            let (start, first) = room.absent(Absent::Omitted, (taken.len(), 0));
            for (at, own) in members.iter_mut().enumerate() {
                let register = start.saturating_add(at);
                own.first = small(first);
                own.register = Some(short(register));
                let lanes = first.saturating_add(own.cells.len());
                let before = taken.get(register).map(|one| (one.lanes, one.holes)).absent(Absent::PastEnd, (0, 0));
                let skipped = (before.0..first).fold(before.1, |holes, lane| holes | 1_u8.wrapping_shl(short(lane)));
                let next = Taken { lanes: lanes.max(before.0), holes: skipped & !own.mask(), mode: own.mode, role: own.role };
                match taken.get_mut(register) {
                    Some(slot) => *slot = next,
                    None => taken.push(next),
                }
            }
        }
        for (at, own) in &mut self.twins {
            if let Some(first) = self.all.get(*at) {
                (own.register, own.first) = (first.register, first.first);
            }
        }
        self.joined();
    }
}
