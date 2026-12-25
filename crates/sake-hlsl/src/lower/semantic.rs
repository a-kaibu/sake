//! 決まった意味の名前と、入力と出力の行の確かめ。

use sake_shader::preprocess::Place;
use crate::lower::Note;
use crate::lower::convert::{Sort, sort};
use crate::lower::signature::{Element, Rows, Stage, Target};

/// 行の役目。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Role {
    /// 決まった意味を持たない。
    Plain,
    /// 決まった意味。署名に書く番号。
    Named(u32),
    /// 画素の色。
    Color,
    /// レジスタを持たない決まった意味。命令での引数の種類の番号。
    Special(u32),
}

/// 深さの出力の、引数の種類の番号。
const DEPTH: u32 = 12;
/// 覆う標本の出力の、引数の種類の番号。
const MASK: u32 = 15;
/// 覆う標本の入力の、引数の種類の番号。
const COVER: u32 = 35;
/// 元の深さ以上の深さの出力の、引数の種類の番号。
const DEEPER: u32 = 38;
/// 元の深さ以下の深さの出力の、引数の種類の番号。
const NEARER: u32 = 39;
/// ステンシルの出力の、引数の種類の番号。
pub(super) const STENCIL: u32 = 41;
/// 全部を覆う標本の入力の、引数の種類の番号。
pub(super) const INNER: u32 = 42;

impl Role {
    /// 署名に書く番号。
    ///
    /// # 契約
    /// - 後: 署名に書く番号 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(Self) -> u32)]
    pub(super) const fn number(self) -> u32 {
        match self {
            Self::Named(number) => number,
            Self::Plain | Self::Color | Self::Special(_) => 0,
        }
    }

    /// 出力なら、必ず書くものか。
    ///
    /// # 契約
    /// - 後: 出力なら、必ず書くものなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(Self) -> bool)]
    pub(super) const fn required(self) -> bool {
        match self {
            Self::Named(_) => true,
            Self::Special(kind) => matches!(kind, DEPTH | MASK),
            Self::Plain | Self::Color => false,
        }
    }

    /// レジスタを持たないか。
    ///
    /// # 契約
    /// - 拒む: 当てはまるものが無ければ `None`
    /// - 後: レジスタを持たないか @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(Self) -> Option<u32>)]
    pub(super) const fn special(self) -> Option<u32> {
        if let Self::Special(kind) = self { Some(kind) } else { None }
    }
}

/// 行 `own` の役目。使えなければ、誤り。
///
/// # 契約
/// - 拒む: 読めない形なら `Err`
/// - 後: 行 `own` の役目。使えなければ、誤り @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&Element, Target, bool) -> Result<Role, Note>)]
fn role(own: &Element, target: Target, output: bool) -> Result<Role, Note> {
    let lower = own.name.to_ascii_lowercase();
    let side = if output { "output" } else { "input" };
    let invalid = || Note::wrong(own.mark, "X4502", format!("invalid {} {side} semantic '{}'", target.name(), own.title()));
    let Some(name) = lower.strip_prefix(b"sv_") else {
        return if target.stage == Stage::Pixel && output { Err(invalid()) } else { Ok(Role::Plain) };
    };
    let shared = match name {
        b"position" => Some(Role::Named(1)),
        b"clipdistance" => Some(Role::Named(2)),
        b"culldistance" => Some(Role::Named(3)),
        b"rendertargetarrayindex" => Some(Role::Named(4)),
        b"viewportarrayindex" => Some(Role::Named(5)),
        _ => None,
    };
    let modern = target.major >= 5;
    let found = match (target.stage, output) {
        (Stage::Vertex, false) => match name {
            b"vertexid" => Some(Role::Named(6)),
            b"instanceid" => Some(Role::Named(8)),
            _ => shared.map(|_| Role::Plain),
        },
        (Stage::Vertex, true) => shared,
        (Stage::Pixel, false) => match name {
            b"primitiveid" => Some(Role::Named(7)),
            b"instanceid" => Some(Role::Plain),
            b"isfrontface" => Some(Role::Named(9)),
            b"sampleindex" if (target.major, target.minor) < (4, 1) => {
                return Err(Note::wrong(own.mark, "X4502", format!("SV_SampleIndex isn't supported on {}", target.name())));
            }
            b"sampleindex" => Some(Role::Named(10)),
            b"coverage" | b"innercoverage" if !modern => {
                return Err(Note::wrong(own.place, "X4502", format!("{} input not supported on {}", own.title(), target.name())));
            }
            b"coverage" => Some(Role::Special(COVER)),
            b"innercoverage" => Some(Role::Special(INNER)),
            _ => shared,
        },
        (Stage::Pixel, true) => match name {
            b"target" => Some(Role::Color),
            b"depth" => Some(Role::Special(DEPTH)),
            b"depthgreaterequal" if modern => Some(Role::Special(DEEPER)),
            b"depthlessequal" if modern => Some(Role::Special(NEARER)),
            b"stencilref" if modern => Some(Role::Special(STENCIL)),
            b"coverage" if (target.major, target.minor) < (4, 1) => {
                return Err(Note::wrong(own.place, "X4503", format!("SV_Coverage not supported on {}", target.name())));
            }
            b"coverage" => Some(Role::Special(MASK)),
            _ => None,
        },
    };
    found.ok_or_else(invalid)
}

/// 決まった意味を確かめ、役目を入れる。
///
/// # 契約
/// - 拒む: 読めない形なら `Err`
/// - 後: 決まった意味を確かめ、役目を入れる @test(sake::guests d3dcompile::the_default_host_matches_windows)
/// - 変える: rows
/// - 失敗: 変えうる rows — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&mut Rows, Target, bool) -> Result<(), Vec<Note>>)]
pub(super) fn meant(rows: &mut Rows, target: Target, output: bool) -> Result<(), Vec<Note>> {
    let mut notes = Vec::new();
    let side = if output { "output" } else { "input" };
    for own in &mut rows.all {
        own.role = match role(own, target, output) {
            Ok(role) => role,
            Err(note) => return Err(vec![note]),
        };
        let limit = match own.role {
            Role::Color => 7,
            Role::Named(2 | 3) => 1,
            Role::Plain | Role::Named(_) | Role::Special(_) => u32::MAX,
        };
        let title = own.title();
        if own.index > limit {
            notes.push(Note::wrong(own.mark, "X4502", format!("invalid {side} semantic '{title}': Legal indices are in [0,{limit}]")));
            if own.role == Role::Color {
                notes.push(Note::wrong(own.mark, "X4502", format!("invalid {} {side} semantic '{title}'", target.name())));
            }
            continue;
        }
        let real = sort(own.scalar) == Sort::Real;
        match own.role {
            Role::Special(DEPTH | DEEPER | NEARER) if own.cells.len() > 1 || !real => {
                notes.push(Note::wrong(own.mark, "X4555", format!("invalid type used for '{title}' output semantics")));
            }
            Role::Named(6 | 8) if target.stage == Stage::Vertex && real => {
                notes.push(Note::wrong(own.mark, "X4555", format!("invalid type used for '{title}' input semantics, must be integral")));
            }
            Role::Named(1) if target.stage == Stage::Pixel => own.mode = if own.mode == 3 || own.mode == 5 { 5 } else { 4 },
            Role::Color => own.register = u8::try_from(own.index).ok(),
            Role::Plain | Role::Named(_) | Role::Special(_) => {}
        }
    }
    if notes.is_empty() { Ok(()) } else { Err(notes) }
}

/// 同じ意味の入力を、1つのレジスタにまとめる。
///
/// # 契約
/// - 拒む: 読めない形なら `Err`
/// - 後: 同じ意味の入力を、1つのレジスタにまとめる @test(sake::guests d3dcompile::the_default_host_matches_windows)
/// - 変える: rows
/// - 失敗: 変えうる rows — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&mut Rows) -> Result<(), Vec<Note>>)]
pub(super) fn shared(rows: &mut Rows) -> Result<(), Vec<Note>> {
    let mut firsts: Vec<Element> = Vec::new();
    let mut twins = Vec::new();
    for own in core::mem::take(&mut rows.all) {
        let Some(at) = firsts.iter().position(|first| first.index == own.index && first.name.eq_ignore_ascii_case(&own.name)) else {
            firsts.push(own);
            continue;
        };
        let same = firsts.get(at).is_some_and(|first| first.cells.len() == own.cells.len() && first.component() == own.component() && first.mode == own.mode);
        if !same {
            let text = format!("Duplicated input semantics can't change type, size, or layout ('{}').", own.title());
            return Err(vec![Note::wrong(own.mark, "X3536", text)]);
        }
        twins.push((at, own));
    }
    rows.all = firsts;
    rows.twins = twins;
    Ok(())
}

/// 同じ意味の出力を断る。
///
/// # 契約
/// - 拒む: 読めない形なら `Err`
/// - 後: 同じ意味の出力を断る @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&Rows) -> Result<(), Vec<Note>>)]
pub(super) fn single(rows: &Rows) -> Result<(), Vec<Note>> {
    let (mut warnings, mut wrongs) = (Vec::new(), Vec::new());
    for (at, own) in rows.all.iter().enumerate() {
        let Some(first) = rows.all.iter().take(at).find(|first| first.index == own.index && first.name.eq_ignore_ascii_case(&own.name)) else {
            continue;
        };
        let pair = format!("output semantic '{}' and output semantic '{}'", first.title(), own.title());
        if own.role == Role::Plain {
            warnings.push(Note { wrong: false, ..Note::wrong(own.mark, "X4711", format!("Duplicate non-system value semantic definition: {pair}")) });
            let text = format!("output {}{} used more than once", String::from_utf8_lossy(&own.name), own.index);
            wrongs.push(Note::wrong(own.mark, "X4503", text));
        } else {
            return Err(vec![Note::wrong(own.mark, "X4574", format!("Duplicate system value semantic definition: {pair}"))]);
        }
    }
    if wrongs.is_empty() {
        return Ok(());
    }
    warnings.extend(wrongs);
    Err(warnings)
}

/// 署名の決まりに合うか確かめる。
///
/// # 契約
/// - 後: 署名の決まりに合うか確かめる @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&Rows, Target, bool) -> Vec<Note>)]
pub(super) fn verified(rows: &Rows, target: Target, output: bool) -> Vec<Note> {
    let side = if output { "Output" } else { "Input" };
    let mut notes = Vec::new();
    let wrong = |own: &Element, text: String| Note::wrong(own.place, "X4576", text);
    let mut generated = false;
    for (at, own) in rows.all.iter().enumerate() {
        let title = own.title();
        let entry = |text: &str| wrong(own, format!("{side} signature parameter {title} (1-based Entry {at}) type must be {text}. "));
        match own.role {
            Role::Named(1) if own.cells.len() != 4 || own.component() != 3 => {
                if output && own.cells.len() < 4 {
                    notes.push(Note::wrong(own.place, "X4577", format!("Not all elements of {title} were written")));
                }
                notes.push(entry("float32 and mask must be xyzw"));
            }
            Role::Named(4..=10) if own.cells.len() != 1 || own.component() != 1 => notes.push(entry("a scalar uint")),
            Role::Plain | Role::Named(_) | Role::Color | Role::Special(_) => {}
        }
        let makes = target.stage == Stage::Pixel && matches!(own.role, Role::Named(9 | 10));
        if generated && !makes && !output && own.register.is_some() {
            let text = format!("Non system-generated input signature parameter ({title}) cannot appear after a system generated value.");
            notes.push(wrong(own, text));
        }
        generated |= makes;
    }
    notes
}

impl Note {
    /// 位置 `place` の誤り。
    ///
    /// # 契約
    /// - 後: 位置 `place` の誤り @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(Place, &str, String) -> Self)]
    pub(super) const fn wrong(place: Place, code: &'static str, text: String) -> Self {
        Self { place: Some(place), wrong: true, code, text }
    }
}
