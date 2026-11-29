//! 契約を本体と照らし、証拠を確かめる。

use super::*;

impl Evidence {
    /// リポジトリから集める。`ledger` は不変条件の台帳、`verus` は Verus の一覧。
    #[must_use]
    pub fn gather(repo: &Repo, ledger: &str, verus: &str, tests: &str) -> Evidence {
        let registry = repo.text(tests).lines().map(str::trim).filter(|line| !line.is_empty()).map(str::to_owned).collect();
        let mut found = Evidence { registry, ..Evidence::default() };
        for (path, text) in repo.under("", "") {
            if path.ends_with(".rs") {
                for name in marked_fns(text, "#[test]") {
                    let count = found.tests.entry(name).or_insert(0);
                    *count = count.saturating_add(1);
                }
                found.proofs.extend(marked_fns(text, "#[kani::proof]"));
            } else if path.ends_with(".lean") {
                for word in ["theorem ", "lemma "] {
                    for rest in text.split(word).skip(1) {
                        if let Some(name) = rest.split_whitespace().next() {
                            found.lean.insert(name.to_owned());
                        }
                    }
                }
            } else if path.ends_with(".tla") {
                let module = path.rsplit('/').next().and_then(|name| name.strip_suffix(".tla")).unwrap_or("");
                for line in text.lines() {
                    if let Some((name, _)) = line.split_once(" ==") {
                        let name = name.split('(').next().unwrap_or("").trim();
                        if !name.is_empty() && !name.contains(' ') {
                            found.tla.insert(format!("{module}:{name}"));
                        }
                    }
                }
            }
        }
        for line in repo.text(verus).lines().filter(|line| !line.starts_with('#')) {
            if let Some(name) = line.split('\t').next().and_then(|path| path.rsplit("::").next()) {
                found.verus.insert(name.to_owned());
            }
        }
        for line in repo.text(ledger).lines() {
            if let Some(id) = line.strip_prefix("id = \"").and_then(|rest| rest.strip_suffix('"')) {
                found.invariants.insert(id.to_owned());
            }
        }
        found
    }

    /// 印が実在するものを指すか。指さなければ理由。
    pub(super) fn check(&self, kind: &str, arg: &str, key: Key, func: &Func, frames: &BTreeSet<String>) -> Result<(), String> {
        let known = |set: &BTreeSet<String>, what: &str| if set.contains(arg) { Ok(()) } else { Err(format!("{what} `{arg}` が無い")) };
        match kind {
            "test" => self.test(arg),
            "kani" => known(&self.proofs, "Kani の証明"),
            "verus" => known(&self.verus, "Verus の一覧の関数"),
            "lean" => known(&self.lean, "Lean の定理"),
            "tla" => known(&self.tla, "TLA+ の定義"),
            "inv" => arg.split(',').map(str::trim).try_for_each(|id| if self.invariants.contains(id) { Ok(()) } else { Err(format!("台帳の不変条件 `{id}` が無い")) }),
            "flux" if func.flux.is_some() => Ok(()),
            "flux" => Err("篩型の仕様 (flux::spec) が無いのに @flux としている".to_owned()),
            "frame" if frames.contains(&func.name) && func.type_name() == Some("Kernel") => Ok(()),
            "frame" => Err("操作ごとの変える範囲の検査 (Operation::frame) に無いのに @frame としている".to_owned()),
            "type" | "caller" if key == Key::Pre => Ok(()),
            "type" => Err("@type は「前」(型が守る呼ぶ側の責任) にだけ使う".to_owned()),
            "caller" => Err("@caller は「前」(確かめずに呼ぶ側に任せること) にだけ使う".to_owned()),
            other => Err(format!("知らない証拠の種類 @{other}")),
        }
    }
}

impl Evidence {
    /// `@test(arg)` が一つの試験を指すか。`arg` は試験の関数の名前か、走った試験の一覧の行
    /// (`crate::binary module::name`)。同じ名前の試験が複数あれば、名前だけでは指さない。
    fn test(&self, arg: &str) -> Result<(), String> {
        if arg.contains(' ') {
            return if self.registry.contains(arg) { Ok(()) } else { Err(format!("走った試験の一覧に `{arg}` が無い")) };
        }
        match self.tests.get(arg).copied().unwrap_or(0) {
            0 => Err(format!("試験 `{arg}` が無い")),
            1 => Ok(()),
            many => {
                let named: Vec<&str> = self.registry.iter().filter(|line| line.ends_with(&format!("::{arg}")) || line.ends_with(&format!(" {arg}"))).take(3).map(String::as_str).collect();
                Err(format!("試験 `{arg}` は {many} 個ある。走った試験の一覧の行 (crate・binary・module を含む) で一つを指す (例: {named:?})"))
            }
        }
    }
}

/// 属性 `mark` (`#[test]` など) の付いた関数の名前。試験の中の補助の関数は試験ではない。
pub(super) fn marked_fns(text: &str, mark: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut marked = false;
    for line in text.lines().map(str::trim) {
        if line == mark {
            marked = true;
            continue;
        }
        if line.is_empty() || line.starts_with("#[") || line.starts_with("///") || line.starts_with("//") {
            continue;
        }
        if marked {
            let rest = line.split_once("fn ").map(|(_, rest)| rest).unwrap_or("");
            let name: String = rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
            if !name.is_empty() {
                names.push(name);
            }
        }
        marked = false;
    }
    names
}

/// 範囲の中の trait の実装 `func` の本体が変えうる場所が、trait `name` の宣言の「変える」の中にあるか。
fn check_impl_frame(funcs: &Funcs, func: &Func, name: &str, unique: &BTreeSet<String>, report: &mut Report) {
    let declared = funcs.named(&func.name).find(|decl| matches!(&decl.owner, Owner::TraitDecl(owner) if owner == name));
    // 宣言に契約がまだ無ければ、宣言の側で知らせる。
    let Some(declared) = declared.filter(|declared| declared.contract.is_some()) else { return };
    let places = match frame_of(declared).map(frame_places) {
        Some(Ok(places)) => places,
        // 宣言の書き方の誤りは宣言の側で知らせる。「変える」が無ければ、何も変えない約束。
        Some(Err(_)) => return,
        None => Vec::new(),
    };
    // 宣言の引数の名前を、実装の引数の名前に移す。
    let renamed: Vec<Place> = places
        .iter()
        .map(|place| {
            let at = declared.params.iter().position(|(param, _, _)| *param == place.base);
            let base = at.and_then(|at| func.params.get(at)).map_or_else(|| place.base.clone(), |(param, _, _)| param.clone());
            Place { base, field: place.field.clone() }
        })
        .collect();
    let mut flow = Flow::new(funcs, func, unique);
    if let Some(body) = &func.body {
        let _ = flow.block(body, false, true);
    }
    for write in &flow.writes {
        if !renamed.iter().any(|place| place.covers(write)) {
            report.add(&func.path, func.line, format!("{}: 本体が {} を変えうるのに、trait の宣言 {name}::{} の「変える」に無い", func.shown(), write.shown(), func.name));
        }
    }
}

/// 関数の契約を一つ確かめる。
pub(super) fn check_func(funcs: &Funcs, func: &Func, evidence: &Evidence, setting: &Setting<'_>, unique: &BTreeSet<String>, report: &mut Report) {
    let (demands, frames) = (setting.demands, setting.frames);
    if let Owner::TraitImpl(name, _) = &func.owner {
        // 範囲の外の trait (標準ライブラリなど) の実装の契約は、その trait の文書が持つ。
        if !funcs.traits.contains(name) {
            return;
        }
        // 範囲の中の trait の実装は、宣言の契約に従う。本体が変えうる場所は、宣言の「変える」の中に
        // なければならない (引数は位置で対応させる)。
        check_impl_frame(funcs, func, name, unique, report);
        // 実装が自分の契約を書いたなら、それも本体と合わなければならない (宣言より細かい約束が古くならない)。
        if func.contract.is_none() {
            return;
        }
    }
    let Some(contract) = &func.contract else {
        report.add(&func.path, func.line, format!("{} に契約 (`{HEADING}` の節) が無い", func.shown()));
        return;
    };
    for (line, why) in &contract.malformed {
        report.add(&func.path, *line, format!("{}: 契約の書き方の誤り: {why}", func.shown()));
    }
    let need = |key: Key, report: &mut Report| -> Option<Clause> {
        let clause = contract.get(key).cloned();
        if clause.is_none() {
            report.add(&func.path, contract.line, format!("{}: 契約に「{}」が無い", func.shown(), key.word()));
        }
        clause
    };
    let pre = need(Key::Pre, report);
    let post = need(Key::Post, report);
    let refuse = if func.result || func.option { need(Key::Refuse, report) } else { contract.get(Key::Refuse).cloned() };
    // 本体の書き込みと、失敗の経路。
    let mut flow = Flow::new(funcs, func, unique);
    if let Some(body) = &func.body {
        let _ = flow.block(body, false, true);
    }
    let writes = flow.writes.clone();
    if func.lends && flow.plain {
        report.add(&func.path, func.line, format!("{}: 書き換えられる参照を返す関数が、それ自身でも書き込む。貸すだけの関数と、書き込む関数に分ける", func.shown()));
    }
    let has_unique = func.receiver == Receiver::Unique || func.params.iter().any(|(_, _, unique)| *unique);
    let frame = if has_unique || !writes.is_empty() { need(Key::Frame, report) } else { contract.get(Key::Frame).cloned() };
    if let Some(frame) = &frame {
        match frame_places(frame) {
            Err(why) => report.add(&func.path, frame.line, format!("{}: {why}", func.shown())),
            Ok(places) => {
                check_places(func, funcs, &places, frame.line, report);
                for write in &writes {
                    if !places.iter().any(|place| place.covers(write)) {
                        report.add(&func.path, frame.line, format!("{}: 本体が {} を変えうるのに「変える」に無い", func.shown(), write.shown()));
                    }
                }
                if func.body.is_some() {
                    for place in &places {
                        if !writes.iter().any(|write| place.covers(write) || write.covers(place)) {
                            report.add(&func.path, frame.line, format!("{}: 「変える」の {} を本体は変えない (契約が古い)", func.shown(), place.shown()));
                        }
                    }
                }
            }
        }
    }
    if let Some(refuse) = &refuse
        && func.result && func.body.is_some() {
            if refuse.is_none() && flow.exits {
                report.add(&func.path, refuse.line, format!("{}: 失敗で抜ける位置があるのに「拒む」が「なし」", func.shown()));
            }
            if !refuse.is_none() && !flow.exits {
                report.add(&func.path, refuse.line, format!("{}: 失敗で抜ける位置が無いのに「拒む」を書いている", func.shown()));
            }
        }
    if let (true, Some(refuse)) = (func.option && claims_unchanged(func), &refuse) {
        let proven_by_test = refuse.evidence().iter().any(|(kind, _)| matches!(kind.as_str(), "test" | "kani" | "frame"));
        if !flow.late_exits.is_empty() && !proven_by_test {
            let lines: Vec<String> = flow.late_exits.iter().map(usize::to_string).collect();
            report.add(&func.path, refuse.line, format!("{}: 「拒む」が `None` のとき何も変えないと言うのに、書き込みの後に `None` で抜ける (行 {})", func.shown(), lines.join(", ")));
        }
    }
    let fail = if func.result && !writes.is_empty() { need(Key::Fail, report) } else { contract.get(Key::Fail).cloned() };
    if let Some(fail) = &fail {
        check_fail(func, &flow, frame.as_ref(), fail, report);
    }
    let owner = func.type_name().unwrap_or("");
    let changes_owner = func.receiver == Receiver::Unique && writes.iter().any(|write| write.base == "self");
    if changes_owner && demands.invariant_owners.contains(&owner)
        && let Some(inv) = need(Key::Inv, report)
            && !inv.is_none() && inv.evidence().iter().all(|(kind, _)| kind != "inv") {
                report.add(&func.path, inv.line, format!("{}: 「不変」は @inv(識別子) で台帳を指す", func.shown()));
            }
    if func.public && demands.ordered_owners.contains(&owner) {
        let _ = need(Key::Order, report);
    }
    check_evidence(func, contract, evidence, frames, [pre.as_ref(), post.as_ref(), fail.as_ref()], report);
    // 篩型の仕様が入力を絞るなら、「前」はそれを指す。
    if let Some(spec) = &func.flux {
        let inputs = spec.split("->").next().unwrap_or("");
        let narrows = inputs.contains("requires") || inputs.matches('{').count() > 0;
        if narrows && pre.as_ref().is_some_and(|pre| pre.evidence().iter().all(|(kind, _)| kind != "flux")) {
            report.add(&func.path, func.line, format!("{}: 篩型の仕様が入力を絞っているのに、「前」が @flux でそれを指していない", func.shown()));
        }
    }
}

/// 「失敗」が、本体の失敗の経路と「変える」に合う。
pub(super) fn check_fail(func: &Func, flow: &Flow<'_>, frame: Option<&Clause>, fail: &Clause, report: &mut Report) {
    let plain = fail.plain();
    if plain == UNCHANGED {
        let proven_by_test = fail.evidence().iter().any(|(kind, _)| matches!(kind.as_str(), "test" | "kani" | "frame"));
        if !flow.late_exits.is_empty() && !proven_by_test {
            let lines: Vec<String> = flow.late_exits.iter().map(usize::to_string).collect();
            report.add(
                &func.path,
                fail.line,
                format!("{}: 「失敗: 何も変えない」なのに、書き込みの後に失敗で抜ける (行 {})。先に確かめてから変えるか、戻すことを確かめる試験を添える", func.shown(), lines.join(", ")),
            );
        }
    } else if let Some(names) = plain.strip_prefix(MAY_CHANGE) {
        let names = names.split(['—', '-']).next().unwrap_or("");
        let frame_places = frame.as_ref().and_then(|clause| frame_places(clause).ok()).unwrap_or_default();
        for name in names.split([',', '、']).map(str::trim).filter(|name| !name.is_empty()) {
            match Place::parse(name) {
                Some(place) if frame_places.iter().any(|frame| frame.covers(&place)) => {}
                Some(place) => report.add(&func.path, fail.line, format!("{}: 「失敗」の {} が「変える」に無い", func.shown(), place.shown())),
                None => report.add(&func.path, fail.line, format!("{}: 「失敗」の「変えうる」に場所でないものがある: {name}", func.shown())),
            }
        }
    } else {
        report.add(&func.path, fail.line, format!("{}: 「失敗」は「{UNCHANGED}」か「{MAY_CHANGE}場所, … — 理由」で書く", func.shown()));
    }
}

/// 証拠の印が実在し、公開の関数の約束には確かめているものの印がある。
pub(super) fn check_evidence(func: &Func, contract: &Contract, evidence: &Evidence, frames: &BTreeSet<String>, clauses: [Option<&Clause>; 3], report: &mut Report) {
    let [pre, post, fail] = clauses;
    for clause in &contract.clauses {
        for (kind, arg) in clause.evidence() {
            if let Err(why) = evidence.check(&kind, &arg, clause.key, func, frames) {
                report.add(&func.path, clause.line, format!("{}: 「{}」の証拠: {why}", func.shown(), clause.key.word()));
            }
        }
    }
    if func.public {
        let wants = [post, fail, contract.get(Key::Order)];
        for clause in wants.into_iter().flatten() {
            if clause.is_none() {
                continue;
            }
            if clause.evidence().iter().all(|(kind, _)| kind == "type" || kind == "caller") {
                report.add(&func.path, clause.line, format!("{}: 公開の関数の「{}」に、確かめているものの印 (@test(..) など) が無い", func.shown(), clause.key.word()));
            }
        }
        if let Some(pre) = &pre
            && !pre.is_none() && pre.evidence().is_empty() {
                report.add(&func.path, pre.line, format!("{}: 公開の関数の「前」に、守らせる仕組みの印 (@flux、@type など) が無い", func.shown()));
            }
    }
}

pub(super) fn check_places(func: &Func, funcs: &Funcs, places: &[Place], line: usize, report: &mut Report) {
    for place in places {
        if place.base == OUTSIDE_FILES && place.field.is_none() {
            continue;
        }
        let known_base = if place.base == "self" { func.receiver != Receiver::None && func.receiver != Receiver::Value } else { func.params.iter().any(|(name, _, _)| *name == place.base) };
        if !known_base {
            report.add(&func.path, line, format!("{}: 「変える」の {} は self でも引数でもない", func.shown(), place.shown()));
            continue;
        }
        let ty = if place.base == "self" { func.type_name().map(str::to_owned) } else { func.params.iter().find(|(name, _, _)| *name == place.base).map(|(_, ty, _)| ty.clone()) };
        if let (Some(field), Some(fields)) = (&place.field, ty.as_ref().and_then(|ty| funcs.fields_of(&func.path, ty)))
            && !fields.iter().any(|(name, _)| name == field) {
                report.add(&func.path, line, format!("{}: 「変える」の {} という欄は無い", func.shown(), place.shown()));
            }
    }
}

/// 範囲の全ての関数の契約を確かめる。
///
/// `pending` は、まだ契約を書き終えていないファイルの一覧 (一行に一つ、`#` で始まる行は説明)。
/// そこに載ったファイルでは契約が無い関数を咎めないが、書いた契約は確かめる。載っているのに
/// 全ての関数が契約を持つファイルは、一覧から外すよう求める (一覧は減るだけ)。
pub fn check_all(repo: &Repo, files: &[(&str, &str)], setting: &Setting<'_>, report: &mut Report) {
    let pending = setting.pending;
    let funcs = Funcs::read(files.iter().copied(), report);
    let evidence = Evidence::gather(repo, setting.ledger, setting.verus, setting.tests);
    let unique = funcs.unique_methods();
    let waiting: BTreeSet<&str> = repo.text(pending).lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with('#')).collect();
    for path in &waiting {
        if !files.iter().any(|(file, _)| file == path) {
            report.add(pending, 1, format!("{path} は契約を求める範囲に無い"));
        } else if funcs.funcs.iter().filter(|func| func.path == *path).all(|func| func.contract.is_some() || matches!(func.owner, Owner::TraitImpl(..))) {
            report.add(pending, 1, format!("{path} の関数は全て契約を持つ。一覧から外す"));
        }
    }
    for func in &funcs.funcs {
        if func.contract.is_none() && waiting.contains(func.path.as_str()) {
            continue;
        }
        check_func(&funcs, func, &evidence, setting, &unique, report);
    }
}

/// 推定した「変える」を使って、関数の本体をたどる。
pub(super) fn traced<'a>(funcs: &'a Funcs, func: &'a Func, unique: &'a BTreeSet<String>, inferred: &'a Inferred) -> Flow<'a> {
    let mut flow = Flow::new(funcs, func, unique);
    flow.inferred = Some(inferred);
    if let Some(body) = &func.body {
        let _ = flow.block(body, false, true);
    }
    flow
}

/// 全体を含む場所があれば、その中の欄を除く (`self` と `self.a` なら `self`)。
pub(super) fn minimal(places: BTreeSet<Place>) -> Vec<Place> {
    places.iter().filter(|place| !places.iter().any(|other| other != *place && other.covers(place))).cloned().collect()
}

/// 範囲の関数ごとに、本体から読んだ事実 (書き込みうる場所、失敗で抜ける位置) を一行ずつ返す。
/// 契約を書くときの下調べに使う。
#[must_use]
pub fn facts(files: &[(&str, &str)], only: &str) -> Vec<String> {
    let mut report = Report::new("facts");
    let funcs = Funcs::read(files.iter().copied(), &mut report);
    let unique = funcs.unique_methods();
    // 呼んだ関数の「変える」を、契約ではなく本体から推定して、変わらなくなるまで繰り返す。
    let mut inferred: Inferred = funcs.funcs.iter().map(|func| ((func.path.clone(), func.line), Vec::new())).collect();
    for _ in 0..64 {
        let mut next = Inferred::new();
        for func in &funcs.funcs {
            let flow = traced(&funcs, func, &unique, &inferred);
            next.insert((func.path.clone(), func.line), minimal(flow.writes));
        }
        if next == inferred {
            break;
        }
        inferred = next;
    }
    let mut out = Vec::new();
    // `only` が `/` で終われば、その下の全てのファイル。
    for func in funcs.funcs.iter().filter(|func| func.path == only || (only.ends_with('/') && func.path.starts_with(only))) {
        let flow = traced(&funcs, func, &unique, &inferred);
        let writes: Vec<String> = minimal(flow.writes.clone()).iter().map(Place::shown).collect();
        let late: Vec<String> = flow.late_exits.iter().map(usize::to_string).collect();
        let kind = match (&func.owner, func.public) {
            (Owner::TraitImpl(name, _), _) if !funcs.traits.contains(name) => "外のtrait",
            (Owner::TraitImpl(..), _) => "範囲のtrait",
            (_, true) => "公開",
            (_, false) => "非公開",
        };
        out.push(format!(
            "{}:{} {} [{kind}] result={} option={} 変える=[{}] 抜ける={} 書いた後に抜ける=[{}] 契約={}",
            func.path,
            func.line,
            func.shown(),
            func.result,
            func.option,
            writes.join(", "),
            flow.exits,
            late.join(", "),
            func.contract.is_some()
        ));
    }
    out
}

/// 契約の書き方 (docs/contracts.md)。
pub(crate) const CONTRACTS_MD: &str = "docs/contracts.md";
/// まだ契約を書き終えていないファイルの一覧 (減るだけ)。
pub(crate) const CONTRACTS_PENDING: &str = "docs/contracts-pending.txt";
/// 不変条件の台帳。
const LEDGER: &str = "docs/invariants.toml";

/// 契約を求める範囲: 製品の crate。試験・検査・計測・lint の crate は外す。
pub(crate) const SCOPE: [&str; 7] = [
    "crates/sake/src/",
    "crates/sake-cpu/src/",
    "crates/sake-crt/src/",
    "crates/sake-node/src/",
    "crates/sake-ssa/src/",
    "crates/sake-wasm/src/",
    "crates/sake-wasmi/src/",
];

/// 範囲の中の、試験と証明でないファイル。
pub(crate) fn scope(repo: &Repo) -> Vec<(&str, &str)> {
    SCOPE
        .iter()
        .flat_map(|prefix| repo.under(prefix, ".rs"))
        .filter(|(path, _)| !path.ends_with("/tests.rs") && !path.ends_with("/proofs.rs"))
        .collect()
}

/// 規則 `contracts`: 範囲の全ての関数が契約を持ち、契約が本体と食い違わない。
pub(crate) fn contracts(repo: &Repo, report: &mut Report) {
    if !repo.has(CONTRACTS_MD) {
        report.add(CONTRACTS_MD, 1, "契約の書き方の文書が無い");
    }
    let demands = Demands { invariant_owners: &[], ordered_owners: &[] };
    let frames = BTreeSet::new();
    let setting = Setting { ledger: LEDGER, verus: "", pending: CONTRACTS_PENDING, tests: crate::scope::TESTS_TXT, demands, frames: &frames };
    check_all(repo, &scope(repo), &setting, report);
}

/// 規則 contracts が検出しなければならない壊し方。
pub const BREAKS: &[fn(&mut Repo)] = &[
        // 49 個ある名前の試験を、名前だけで指す (どの試験が確かめるか決まらない)。
        |repo| repo.edit("crates/sake/src/win/mutex.rs", |text| text.replacen("@test(sake::mutex mutex::the_default_host_matches_windows)", "@test(the_default_host_matches_windows)", 1)),
        // 走った試験の一覧に無い行で指す (crate・binary・module のどれかが違う)。
        |repo| repo.edit("crates/sake/src/win/mutex.rs", |text| text.replacen("@test(sake::mutex mutex::the_default_host_matches_windows)", "@test(sake::heap mutex::the_default_host_matches_windows)", 1)),
        // 一覧に無いファイルに、契約の無い関数を足す。
        |repo| repo.append("crates/sake-cpu/src/fresh.rs", "/// 足す。\nfn plus(a: u32) -> u32 { a }"),
        // 一覧に無いファイルを、まだ書き終えていないことにする。
        |repo| repo.append(CONTRACTS_PENDING, "crates/sake-lint/src/lib.rs"),
        // 書き込むのに「変える」が「なし」の契約。
        |repo| repo.append("crates/sake-cpu/src/alu.rs", "/// 数える。\n///\n/// # 契約\n/// - 前: なし\n/// - 後: 一つ増える\n/// - 変える: なし\nfn count(n: &mut u32) { *n = n.wrapping_add(1); }"),
        // 書いた後で失敗するのに「何も変えない」と言う契約。
        |repo| repo.append("crates/sake-cpu/src/alu.rs", "/// 置く。\n///\n/// # 契約\n/// - 前: なし\n/// - 拒む: 0 なら失敗\n/// - 後: 置いた\n/// - 変える: n\n/// - 失敗: 何も変えない\nfn put(n: &mut u32, v: u32) -> Result<(), ()> { *n = v; if v == 0 { return Err(()); } Ok(()) }"),
        // 実在しない試験を証拠にする。
        |repo| repo.append("crates/sake-cpu/src/alu.rs", "/// 同じ。\n///\n/// # 契約\n/// - 前: なし\n/// - 後: 同じ値 @test(no_such_test_anywhere)\npub fn same(a: u32) -> u32 { a }"),
        // 同じ名前の型が crate ごとにある (sake-cpu と sake-ssa の `Regs`)。他の crate の型の欄を挙げる。
        |repo| repo.append("crates/sake-ssa/src/lift.rs", "impl Regs {\n    /// 消す。\n    ///\n    /// # 契約\n    /// - 前: なし\n    /// - 後: 0\n    /// - 変える: self.eax\n    fn wipe(&mut self) { self.regs = [Value(0); 8]; }\n}"),
        // 篩型の仕様 (`flux_rs::spec`) を消したのに @flux を残す。
        |repo| repo.edit("crates/sake-cpu/src/state.rs", |text| text.replacen("    #[flux_rs::spec(fn(Self) -> u32{v: v == 8 || v == 16 || v == 32})]\n", "", 1)),
        // 共有の参照の欄 (`&[u8]`) は書き換えられないのに「変える」に挙げる。
    |repo| repo.append("crates/sake-cpu/src/alu.rs", "struct Peek<'a> { bytes: &'a [u8], at: usize }\nimpl Peek<'_> {\n    /// 進める。\n    ///\n    /// # 契約\n    /// - 前: なし\n    /// - 後: 一つ進む\n    /// - 変える: self.at, self.bytes\n    fn step(&mut self) -> u8 { let byte = self.bytes.get(self.at).copied().unwrap_or(0); self.at = self.at.wrapping_add(1); byte }\n}"),
    // `get_or_insert` で入れて貸す関数の「変える」から、貸す先を外す。
    |repo| repo.edit("crates/sake-cpu/src/exec/x87.rs", |text| text.replacen("    /// - 変える: self.fpu\n", "", 1)),
    // 貸す呼び出しの結果 (`self.fpu().pop()`) を変える関数の「変える」から、貸す先を外す。
    |repo| repo.edit("crates/sake-cpu/src/exec/x87.rs", |text| text.replacen("/// - 変える: raised.c1, raised.flags, self.fpu, self.next\n", "/// - 変える: raised.c1, raised.flags, self.next\n", 1)),
    // 書き換えられる指し先 (`out.as_mut_ptr()`) を外の関数へ渡すのに、「変える」から外す。
    |repo| repo.edit("crates/sake-node/src/imports.rs", |text| text.replacen("/// - 変える: out\n", "", 1)),
    // 範囲の外の crate の型 (`&mut TypeSection`) のメソッドを呼ぶのに、「変える」から外す。
    |repo| repo.edit("crates/sake-wasm/src/emit.rs", |text| text.replacen("/// - 変える: types\n", "", 1)),
    // 範囲の中の trait の実装が、閉包の引数 (`get_mut(..).is_some_and(|bytes| ..)`) を通して、宣言の
    // 「変える」に無い場所を書く。
    |repo| repo.edit("crates/sake-wasm/src/region.rs", |text| text.replacen("    fn read(&self, at: u64, out: &mut [u8]) -> bool {\n", "    fn read(&mut self, at: u64, out: &mut [u8]) -> bool {\n        let _ = self.bytes.get_mut(0..0).is_some_and(|bytes| { bytes.fill(0); true });\n", 1)),
    // `RefCell::try_borrow_mut` で借りて書く関数 (内側の可変性) の「変える」から、借りた入れ物を外す。
    |repo| repo.edit("crates/sake-wasmi/src/lib.rs", |text| text.replacen("    /// - 変える: self.shared\n    /// - 失敗: 変えうる self.shared — 借りるだけで、範囲が無ければ", "    /// - 失敗: 何も変えない — 借りるだけで、範囲が無ければ", 1)),
    // 組への代入 `(self.engine, ..) = (..)` で書く欄を「変える」から外す。
    |repo| repo.edit("crates/sake-wasmi/src/lib.rs", |text| text.replacen("/// - 変える: self.engine, self.linker, ", "/// - 変える: self.linker, ", 1)),
    // 範囲の外の crate から `use` した型 (`wasmi::Memory`) を、範囲の中の同じ名前の型 (`sake::Memory`) と
    // 取り違えると、そのメソッドを呼んでも変えると数えない。
    |repo| repo.edit("crates/sake-wasmi/src/lib.rs", |text| text.replacen("        for slot in core::mem::take(&mut self.linked) {\n", "        let _ = self.memory.ty(&shared.store);\n        for slot in core::mem::take(&mut self.linked) {\n", 1)),
    // 標準ライブラリの型のメソッド (`Vec::get`) を、範囲の中の同じ名前の `&mut self` のメソッドと取り違えて
    // 書き込みと数えると、読むだけの欄を「変える」に書いても古いと言えない。
    |repo| repo.edit("crates/sake-ssa/src/eval.rs", |text| text.replacen("/// - 変える: self.cursor, self.values\n", "/// - 変える: self.cursor, self.loaded, self.values\n", 1)),
    // `Box<Inner>` の欄のメソッドは中の型 (`Inner`) のメソッドである。それを読まずに「変える」から外す。
    |repo| repo.edit("crates/sake/src/session.rs", |text| text.replacen("    /// - 変える: self.inner\n    /// - 失敗: 何も変えない @test(inputs_are_refused_when_full_or_backwards)\n", "    /// - 失敗: 何も変えない @test(inputs_are_refused_when_full_or_backwards)\n", 1)),
    // 欄の欄 (`self.shadow.regs.get(..)`) の型を見ずに、名前の同じ `&mut self` のメソッドと取り違えると、読むだけの
    // 欄を「変える」に書いても古いと言えない。
    |repo| repo.edit("crates/sake-wasm/src/emit.rs", |text| text.replacen("    /// - 変える: self.code\n    fn next_reg(", "    /// - 変える: self.code, self.shadow\n    fn next_reg(", 1)),
    // `Box<[u8]>` の `get` (切れ端のメソッド) は読むだけである。
    |repo| repo.edit("crates/sake/src/svc/audio.rs", |text| text.replacen("/// - 変える: out, self.len, self.read, self.underrun\n", "/// - 変える: out, self.bytes, self.len, self.read, self.underrun\n", 1)),
    // 取り出す前に書いてから、何も取り出さずに `None` で抜ける。
    |repo| repo.edit("crates/sake/src/host/input.rs", |text| text.replacen("        self.0.pop_front_if(", "        self.0.make_contiguous();\n        self.0.pop_front_if(", 1)),
    // `&mut` で受け取る引数へ欄 (`Memory::new(env.kernel, process, env.backings)`) を渡すのに、「変える」から外す。
    |repo| repo.edit("crates/sake/src/win/calls.rs", |text| text.replacen("    /// - 変える: env, self\n    /// - 失敗: 変えうる env, self — バッファへ書いた後で止まる", "    /// - 変える: self\n    /// - 失敗: 変えうる self — バッファへ書いた後で止まる", 1)),
    // ホストのファイルを書く (`std::fs::write`) のに、「変える」から `外のファイル` を外す。
    |repo| repo.edit("crates/sake/src/main.rs", |text| text.replacen("/// - 変える: 外のファイル\n/// - 失敗: 変えうる 外のファイル — 書く途中で", "/// - 失敗: 何も変えない — 書く途中で", 1)),
    // 標準の入れ物の `remove` の前に書いてから、何も消さずに `None` で抜ける。
    |repo| repo.edit("crates/sake/src/win/gdi/mod.rs", |text| text.replacen("        self.objects.remove(&handle)\n", "        self.objects.retain(|_, _| true);\n        self.objects.remove(&handle)\n", 1)),
    // 欄へ代入してから失敗で抜ける (ローカル変数への書き込みを数えないことが、欄への代入を見逃さない)。
    |repo| repo.edit("crates/sake/src/win/handles.rs", |text| text.replacen("        let index = Handles::index(handle)?;\n        // 開いている", "        self.free = Vec::new();\n        let index = Handles::index(handle)?;\n        // 開いている", 1)),
    // 開いたファイル (`File`) を持つ欄から取り出して書く (`write_all`) のに、「変える」から `外のファイル` を外す。
    |repo| repo.edit("crates/sake/src/host/native.rs", |text| text.replacen("    /// - 変える: self.open, 外のファイル\n    /// - 失敗: 変えうる self.open, 外のファイル", "    /// - 変える: self.open\n    /// - 失敗: 変えうる self.open", 1)),
    // 開き方 (`OpenOptions`) の `open` で作る・切り詰めるのに、「変える」から `外のファイル` を外す。
    |repo| repo.edit("crates/sake/src/host/native.rs", |text| text.replacen("    /// - 変える: self.next_token, self.open, 外のファイル\n    /// - 失敗: 変えうる 外のファイル — 作るか", "    /// - 変える: self.next_token, self.open\n    /// - 失敗: 何も変えない — 作るか", 1)),
    // 範囲の中の trait の実装が自分の契約を書いたなら、それも確かめる (宣言の「変える」の内でも、実装の「変える」から外せば誤り)。
    |repo| repo.edit("crates/sake/src/trace/recorder.rs", |text| text.replacen("`Close` を記録の終わりに足す @test(any_recorded_run_replays_the_same)\n    /// - 変える: self.events, self.host\n", "`Close` を記録の終わりに足す @test(any_recorded_run_replays_the_same)\n    /// - 変える: self.host\n", 1)),
    // 標準の `Instant` の `elapsed` は読むだけである (書き込みと数えると、「変える」に書いても古いと言えない)。
    |repo| repo.edit("crates/sake/src/host/native.rs", |text| text.replacen("    /// - 後: 作ってからの実時間 (u64 のナノ秒の上限で止まる)\n    fn elapsed(&self)", "    /// - 後: 作ってからの実時間 (u64 のナノ秒の上限で止まる)\n    /// - 変える: self.start\n    fn elapsed(&self)", 1)),
    // 必ず `return` で抜けない枝の書き込みは、その後の失敗の経路へ続く。
    |repo| repo.edit("crates/sake/src/win/user/mod.rs", |text| text.replacen("        let code = queue.quit?;\n", "        if remove {\n            queue.quit = None;\n        }\n        let code = queue.quit?;\n", 1)),
    // `iter_mut()` から取り出した要素 (`min_by_key`) のメソッドは、入れ物の欄を書く。
    |repo| repo.edit("crates/sake/src/win/user/mod.rs", |text| text.replacen("`remove` なら期限を進める @test(taking_follows_the_windows_order)\n    /// - 変える: self.timers\n", "`remove` なら期限を進める @test(taking_follows_the_windows_order)\n", 1)),
    // 書いてから、標準の入れ物の `remove` の結果 (無ければ `None`) をそのまま返す。
    |repo| repo.edit("crates/sake/src/win/user/mod.rs", |text| text.replacen("                return queue.posted.remove(at);\n", "                queue.posted.make_contiguous();\n                return queue.posted.remove(at);\n", 1)),
    // 書いてから `a.or_else(|| b)` の失敗で抜ける。
    |repo| repo.edit("crates/sake/src/win/user/mod.rs", |text| text.replacen("        self.take_posted(thread, filter, remove, now).or_else(", "        self.timers.shrink_to_fit();\n        self.take_posted(thread, filter, remove, now).or_else(", 1)),
    // 書き換えられる参照を返す関数 (`clipper_mut(win, ..)`) を通した代入は、その関数の「変える」の欄 (`win.ddraw`) を書く。
    |repo| repo.edit("crates/sake/src/win/ddraw/surface.rs", |text| text.replacen("/// - 変える: win.ddraw\n/// - 失敗: 何も変えない\npub(super) fn set_hwnd(", "/// - 変える: win.user\n/// - 失敗: 何も変えない\npub(super) fn set_hwnd(", 1)),
    // 貸すだけの関数の呼び出しは、それ自身では書かない (読むだけなら「変える」に書くと古い)。
    |repo| repo.edit("crates/sake/src/win/ddraw/surface.rs", |text| text.replacen("/// - 変える: env\n/// - 失敗: 変えうる env — 書く途中で止まる\npub(super) fn get_hwnd(", "/// - 変える: env, win.ddraw\n/// - 失敗: 変えうる env — 書く途中で止まる\npub(super) fn get_hwnd(", 1)),
    // 貸す関数の結果を束ねた変数を通して書いてから、失敗で抜ける。
    |repo| repo.edit("crates/sake/src/win/ddraw/api.rs", |text| text.replacen("    let device = device_mut(win, api, this)?;\n    device.children = device.children.checked_add(1)", "    let device = device_mut(win, api, this)?;\n    device.children = 0;\n    device.children = device.children.checked_add(1)", 1)),
    // `Option::get_or_insert` は、貸す関数の外では空きを埋める書き込みである。
    |repo| repo.edit("crates/sake/src/mem.rs", |text| text.replacen("の「無い」の fault を返す\n    /// - 変える: self.broken\n", "の「無い」の fault を返す\n    /// - 変える: なし\n", 1)),
    // 共有の参照の欄 (`kernel: &'a Kernel`) の上のメソッドは書かない (「変える」に挙げると古い)。
    |repo| repo.edit("crates/sake/src/mem.rs", |text| text.replacen("確かめるか読むか書いた\n    /// - 変える: self.backings, self.broken, self.fault, self.region\n", "確かめるか読むか書いた\n    /// - 変える: self.backings, self.broken, self.fault, self.kernel, self.region\n", 1)),
    // 借りた trait object の欄 (`region: &'a mut dyn Region`) の `&mut self` のメソッドは、その欄を書く。
    |repo| repo.edit("crates/sake/src/mem.rs", |text| text.replacen("確かめるか読むか書いた\n    /// - 変える: self.backings, self.broken, self.fault, self.region\n", "確かめるか読むか書いた\n    /// - 変える: self.backings, self.broken, self.fault\n", 1)),
    // `&mut` で受け取った引数を返す値の欄へ入れるのは、呼んだ側へ貸すこと (「変える」に要る)。
    |repo| repo.edit("crates/sake/src/mem.rs", |text| text.replacen("    /// - 変える: backings, region\n    pub fn new(kernel", "    /// - 変える: region\n    pub fn new(kernel", 1)),
    // 初めて使うときに `get_or_insert_with` で作る欄も、「変える」に要る。
    |repo| repo.edit("crates/sake-wasm/src/dispatch.rs", |text| text.replacen("self.engine, self.heads, self.stats\n    /// - 失敗: 変えうる bus, meter, self.blocks, self.bytes, self.chain, self.cold, self.engine, self.heads, self.stats — 上限で空にした置き場", "self.engine, self.stats\n    /// - 失敗: 変えうる bus, meter, self.blocks, self.bytes, self.chain, self.cold, self.engine, self.stats — 上限で空にした置き場", 1)),
    // 範囲の外の trait の object (`meter: &mut dyn Meter`) の上のメソッドは、その引数を変えうる。
    |repo| repo.edit("crates/sake-wasm/src/dispatch/stages.rs", |text| text.replacen("/// - 変える: bus, cpu.fpu, cpu.regs, meter, stats.interpreted, steps\npub(super) fn interpret_one<", "/// - 変える: bus, cpu.fpu, cpu.regs, stats.interpreted, steps\npub(super) fn interpret_one<", 1)),
    // 文書を消す。
        |repo| repo.remove(CONTRACTS_MD),
];
