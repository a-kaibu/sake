//! 入口の関数を下ろす。
use super::*;

/// まだ何も落としていない状態。
///
/// # 契約
/// - 後: まだ何も落としていない状態 @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&Program, Ask, usize, &BTreeMap<usize, (usize, u32)>, &BTreeMap<usize, (usize, u32)>, &[Element], Place) -> Lower)]
pub(super) fn blank<'a>(
    program: &'a Program,
    ask: Ask<'_>,
    entry: usize,
    seats: &'a BTreeMap<usize, (usize, u32)>,
    arrays: &'a BTreeMap<usize, (usize, u32)>,
    outputs: &'a [Element],
    current: Place,
) -> Lower<'a> {
    Lower {
        program,
        target: ask.target,
        entry,
        build: Builder::new(ask.target.major >= 5),
        env: Env::new(),
        path: Path::Alive,
        holes: Vec::new(),
        frames: Vec::new(),
        flags: Vec::new(),
        calls: Vec::new(),
        made: 0,
        seats,
        arrays,
        row: ask.row,
        outputs,
        wrote: vec![Wrote::default(); outputs.len()],
        notes: Vec::new(),
        current,
        slopes: Vec::new(),
        flats: Vec::new(),
        copied: BTreeMap::new(),
        lacks: Vec::new(),
        lost: Vec::new(),
        early: false,
        homeless: None,
        eager: ask.flags & PLAIN == 0,
        precise: Rc::new(Precise::of(program)),
        reader: ask.reader,
    }
}

/// 使わない型。
///
/// # 契約
/// - 拒む: 当てはまるものが無ければ `None`
/// - 後: 使わない型 @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&Type) -> Option<Refusal>)]
pub(super) fn refused(kind: &Type) -> Option<Refusal> {
    use crate::kinds::Scalar;
    layout::leaves(kind).iter().flatten().find_map(|scalar| match scalar {
        Scalar::Double | Scalar::Min16Float | Scalar::Min10Float | Scalar::Min16Int | Scalar::Min12Int | Scalar::Min16Uint => Some(Refusal::SmallOrLargeNumber),
        Scalar::Bool | Scalar::Int | Scalar::Uint | Scalar::Half | Scalar::Float => None,
    })
}

/// `ask` の入口の関数を落とした容器。
///
/// # 契約
/// - 拒む: 読めない形なら `Err`
/// - 後: `ask` の入口の関数を落とした容器 @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&Program, Ask) -> Result<(Vec<u8>, Vec<Note>), Failed>)]
pub(crate) fn lower(program: &Program, ask: Ask<'_>) -> Result<(Vec<u8>, Vec<Note>), Failed> {
    if let Some(what) = program.variables.iter().find_map(|own| refused(&own.kind)) {
        return Err(Failed::Refused(what));
    }
    let entry = program.functions.iter().rposition(|own| own.name == ask.entry && own.body.is_some() && own.owner.is_none());
    let Some((entry, place)) = entry.and_then(|at| program.functions.get(at).map(|own| (at, own.place))) else {
        let name = String::from_utf8_lossy(ask.entry);
        let text = format!("'{name}': entrypoint not found");
        return Err(Failed::Wrong(vec![Note { place: None, wrong: true, code: "X3501", text }]));
    };
    let seats = seats(program, entry, ask.row);
    let [inputs, outputs] = signatures(program, entry, ask.target).map_err(Failed::Wrong)?;
    let mut arrays: BTreeMap<usize, (usize, u32)> = BTreeMap::new();
    loop {
        let mut own = blank(program, ask, entry, &seats, &arrays, &outputs.all, place);
        for input in &inputs.all {
            if input.mode == 1 {
                own.flats.extend(input.register);
            }
        }
        let made = own.fed(&inputs).and_then(|()| own.main());
        match made {
            Ok(()) => {
                let holes = core::mem::take(&mut own.holes);
                let mut steps = core::mem::take(&mut own.build.steps);
                eased(&mut steps, &holes, ask.target.major >= 5);
                own.judged(&steps);
                own.required();
                let mut notes = core::mem::take(&mut own.notes);
                notes.extend(semantic::verified(&inputs, ask.target, false));
                notes.extend(semantic::verified(&outputs, ask.target, true));
                if notes.iter().any(|note| note.wrong) {
                    return Err(Failed::Wrong(notes));
                }
                let (early, homeless) = (own.early, own.homeless);
                let table = core::mem::take(&mut own.build.table);
                let arrays: Vec<(usize, u32)> = arrays.values().copied().collect();
                let wrote = core::mem::take(&mut own.wrote);
                let mut outputs = outputs.all;
                for (row, wrote) in outputs.iter_mut().zip(wrote) {
                    row.used = if row.role.special().is_some() { wrote.all } else { wrote.vague };
                }
                let lowered = Lowered { program, ask, steps, table, inputs: inputs.all, outputs, seats, arrays, early };
                return match output::container(lowered) {
                    Ok(made) => match homeless {
                        None => Ok((made, notes)),
                        Some(place) => {
                            let text = format!("cannot map expression to {} instruction set", ask.target.name());
                            notes.push(Note::wrong(place, "X4532", text));
                            Err(Failed::Wrong(notes))
                        }
                    },
                    Err(Failed::Wrong(faults)) => Err(Failed::Wrong([notes, faults].concat())),
                    Err(refused @ Failed::Refused(_)) => Err(refused),
                };
            }
            Err(Stuck::Array(number)) => {
                let next = arrays.len();
                let size = program.variables.get(number).map(|own| layout::spread(&own.kind, 0).1).absent(Absent::PastEnd, 0);
                if arrays.insert(number, (next, size)).is_some() {
                    return Err(Failed::Refused(Refusal::ResourceValue));
                }
            }
            Err(Stuck::Wrong) => return Err(Failed::Wrong(own.notes)),
            Err(Stuck::Refused(what)) => return Err(Failed::Refused(what)),
        }
    }
}

/// 使った物と `cbuffer`。
///
/// # 契約
/// - 後: 使った物と `cbuffer` @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&[Step]) -> (BTreeSet<(usize, u32)>, Constants))]
pub(in crate::lower) fn touched(steps: &[Step]) -> (BTreeSet<(usize, u32)>, Constants) {
    let mut things = BTreeSet::new();
    let mut constants = Constants::new();
    let mut read = |cell: Cell| {
        if let Base::Constant(block, slot, lane, index) = cell.base {
            constants.entry(block).or_default().push((slot, lane, index.is_some()));
        }
    };
    clean::walk(steps, &mut |step| {
        clean::sources(step).into_iter().for_each(&mut read);
        if let Step::Do(own) = step {
            things.extend(own.fetch.iter().flat_map(|fetch| fetch.resource.into_iter().chain(fetch.sampler)));
        }
    });
    (things, constants)
}

impl<'a> Lower<'a> {
    /// 入口の関数の中身。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 入口の関数の中身 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self) -> Result<(), Stuck>)]
    pub(super) fn main(&mut self) -> Result<(), Stuck> {
        let program = self.program;
        let own = program.functions.get(self.entry).ok_or(Stuck::Wrong)?;
        let body: &'a [crate::tree::Statement] = own.body.as_deref().map(Vec::as_slice).absent(Absent::Omitted, &[]);
        self.early = self.attributed(&own.attributes, Spot::Entry)?.early;
        self.list(body)?;
        if self.path != Path::Gone {
            if !matches!(own.result.kind, Kind::Void) {
                let text = format!("'{}': Not all control paths return a value", String::from_utf8_lossy(&own.name));
                return Err(self.wrong(own.closing, "X3507", text));
            }
            self.finish(&[])?;
        }
        if self.build.steps.last() != Some(&Step::Return) {
            self.build.steps.push(Step::Return);
        }
        Ok(())
    }
}
