//! 整数の計算の命令の、公式の Arm の Sail のモデルから Isla が導いた終わりの状態の式を、Kani の証明が読む Rust の関数にする。
//!
//! Isla は、命令の語一つを記号の値のレジスタで実行し、経路ごとに、その経路に入る条件とレジスタへ書く値を SMT-LIB のビットベクトルの式で出す
//! ([`crate::smt`])。知らないレジスタや事象に会えば、読み飛ばさずに失敗する。

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

use sake_guestbuild::tool::{Pinned, at, made, output, read, write};
use sake_guestbuild::{each, run};

use crate::forms;
use crate::smt::{Node, Scope, bare, native, parse};

/// Isla (BSD 2-Clause) と、その読むモデルの写し (BSD 3-Clause Clear)。
const ISLA: Pinned = Pinned { url: "https://github.com/rems-project/isla", revision: "e9b5d945394277656593a0d429466d7fa0a2b4b3", paths: "/*" };
const MODEL: Pinned = Pinned { url: "https://github.com/rems-project/isla-snapshots", revision: "d8b31014643035a3b11071e56ef30001de3f52ab", paths: "/armv9p4.ir.gz" };
/// 書き出す先。
const SPEC: &str = "crates/sake-arm64/src/proofs/spec.rs";

/// 登録番号でないビットに順に入れる並び。端 (全て 0、全て 1) と、その間。
const PATTERNS: [&str; 3] = ["00000000000000000000000000000000", "11111111111111111111111111111111", "00110011001100110011001100110011"];

/// 証明の組。証明は組ごとに一つ。
const GROUPS: [&str; 14] = [
    "sums", "sums_with_flags", "sums_with_carry", "logic", "logic_with_flags", "bitfields", "wide_moves", "conditional_compares", "conditional_selects",
    "variable_shifts", "reversals", "narrow_products", "wide_products", "widening_products",
];

/// 命令の種類 `name` (`演算_幅_群`) の組。証明しないものは無い。
fn group(name: &str) -> Result<Option<&'static str>, String> {
    let operation = name.split('_').next().unwrap_or(name);
    let one = |names: &[&str]| names.contains(&operation);
    // 命令の群 (名前の終わり) と、その中の演算。
    let ends = |ends: &[&str]| ends.iter().any(|end| name.ends_with(end));
    let group = if ends(&["_addsub_ext", "_addsub_imm", "_addsub_shift"]) && one(&["ADD", "SUB"]) {
        "sums"
    } else if ends(&["_addsub_ext", "_addsub_imm", "_addsub_shift"]) && one(&["ADDS", "SUBS"]) {
        "sums_with_flags"
    } else if ends(&["_addsub_carry"]) && one(&["ADC", "ADCS", "SBC", "SBCS"]) {
        "sums_with_carry"
    } else if ends(&["_log_imm", "_log_shift"]) && one(&["AND", "BIC", "EOR", "EON", "ORR", "ORN"]) {
        "logic"
    } else if ends(&["_log_imm", "_log_shift"]) && one(&["ANDS", "BICS"]) {
        "logic_with_flags"
    } else if ends(&["_bitfield"]) && one(&["BFM", "SBFM", "UBFM"]) || ends(&["_extract"]) && one(&["EXTR"]) {
        "bitfields"
    } else if ends(&["_movewide"]) && one(&["MOVK", "MOVN", "MOVZ"]) {
        "wide_moves"
    } else if ends(&["_condcmp_imm", "_condcmp_reg"]) && one(&["CCMN", "CCMP"]) {
        "conditional_compares"
    } else if ends(&["_condsel"]) && one(&["CSEL", "CSINC", "CSINV", "CSNEG"]) {
        "conditional_selects"
    } else if ends(&["_dp_2src"]) && one(&["ASRV", "LSLV", "LSRV", "RORV"]) {
        "variable_shifts"
    } else if ends(&["_dp_1src"]) && one(&["RBIT", "REV", "REV16", "REV32"]) {
        "reversals"
    // 掛け算の回路は、一つの証明に並べるほど解くのが難しくなるので、二つずつに分ける。
    } else if ends(&["_32A_dp_3src"]) && one(&["MADD", "MSUB"]) {
        "narrow_products"
    } else if ends(&["_64A_dp_3src"]) && one(&["MADD", "MSUB"]) {
        "wide_products"
    } else if ends(&["_64WA_dp_3src"]) && one(&["UMADDL", "UMSUBL"]) {
        "widening_products"
    // Isla は記号の値の実数の割り算を持たない。
    } else if ends(&["_dp_2src"]) && one(&["SDIV", "UDIV"])
        // Isla の経路が、読む値のビットの数だけ倍々に増える。
        || ends(&["_dp_2src"]) && operation.starts_with("CRC32")
        // Isla の経路が読む値のビットの数だけあり、式が大きい。
        || ends(&["_dp_1src"]) && one(&["CLS", "CLZ"])
        // 符号を広げた数の掛け算と 128 ビットの積は、同じ式どうしでも、証明器が上限の時間の中で一致を示せない。
        || ends(&["_dp_3src"]) && one(&["SMADDL", "SMSUBL", "SMULH", "UMULH"])
        // Isla は PC を決まった値で実行する。
        || ends(&["_only_pcreladdr"]) && one(&["ADR", "ADRP"])
    {
        return Ok(None);
    } else {
        return Err(format!("{name}: 証明の組も、入れない理由も無い"));
    };
    Ok(Some(group))
}

/// 証明する語。
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Word {
    /// [`GROUPS`] の番号。
    group: usize,
    /// 命令の種類。
    name: String,
    word: u32,
}

/// 命令の形 `form` の `x` を埋めた語。レジスタは X0 <- X1, X2, X3 に決め、残りは `pattern` から取る。
fn filled(name: &str, form: &str, pattern: &str) -> Result<u32, String> {
    let has = |part: &str| name.contains(part);
    // (欄の上のビットの位置, レジスタの番号)。
    let registers = [
        (27, 0, !has("condcmp")),
        (22, 1, !has("movewide")),
        (11, 2, !(has("_imm") || has("movewide") || has("bitfield") || has("1src"))),
        (17, 3, has("3src")),
    ];
    let register = |at: usize| registers.iter().filter(|(_, _, used)| *used).find_map(|(high, number, _)| Some(number >> (4 - at.checked_sub(*high).filter(|bit| *bit < 5)?) & 1 == 1));
    form.chars().zip(pattern.chars()).enumerate().try_fold(0, |word, (at, (bit, pattern))| {
        let set = match bit {
            '0' => false,
            '1' => true,
            'x' => register(at).unwrap_or(pattern == '1'),
            _ => return Err(format!("{name}: 読めない形 {form}")),
        };
        Ok(word << 1 | u32::from(set))
    })
}

/// 証明する全ての語 (組、種類、語の順)。
fn words(root: &Path) -> Result<Vec<Word>, String> {
    let mut found: BTreeMap<u32, Word> = BTreeMap::new();
    for (name, form) in forms::present(root)? {
        // 整数の計算の命令 (公式の表の Data Processing の Immediate と Register) だけ。
        if form.get(3..6) != Some("100") && form.get(4..7) != Some("101") {
            continue;
        }
        let Some(group) = group(&name)?.and_then(|group| GROUPS.iter().position(|known| *known == group)) else { continue };
        for pattern in PATTERNS {
            let word = filled(&name, &form, pattern)?;
            found.entry(word).or_insert_with(|| Word { group, name: name.clone(), word });
        }
    }
    let mut words: Vec<Word> = found.into_values().collect();
    words.sort();
    Ok(words)
}

/// 式の中の名前。
fn names(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
}

/// 公式のモデルの内側の変数で、命令の結果でないか。
fn inner(register: &str) -> bool {
    ["SEE", "__isla_vector_gpr", "SPESampleInFlight"].contains(&register)
}

/// 経路の、実行の途中の文と、終わりに書くもの。
#[derive(Default)]
struct Trace {
    scope: Scope,
    lines: Vec<String>,
    writes: Vec<String>,
}

impl Trace {
    /// 事象 `event` を足す。
    fn take(&mut self, event: &Node) -> Result<(), String> {
        let unknown = || format!("知らない事象 {event:?}");
        let (kind, items) = event.list().split_first().ok_or_else(unknown)?;
        match (kind.atom().ok_or_else(unknown)?, items) {
            ("branch" | "define-enum", _) => {}
            ("declare-const", [name, sort]) => {
                let (name, width) = name.atom().zip(sort.width()).ok_or_else(unknown)?;
                self.scope.declare(name, width);
                self.lines.push(format!("let {name}: u{} = kani::any();", native(width)));
            }
            ("define-const", [name, value]) => {
                let name = name.atom().ok_or_else(unknown)?;
                let value = self.scope.define(name, value)?;
                self.lines.push(format!("let {name} = {};", bare(&value)));
            }
            ("assert", [condition]) => self.lines.push(format!("if !{} {{ break 'path; }}", self.scope.truth(condition)?)),
            ("read-reg", [register, field, value]) => self.read(register.name().ok_or_else(unknown)?, field, value)?,
            ("write-reg", [register, field, value]) => self.write(register.name().ok_or_else(unknown)?, field, value)?,
            _ => return Err(unknown()),
        }
        Ok(())
    }

    /// レジスタを読む。
    fn read(&mut self, register: &str, field: &Node, value: &Node) -> Result<(), String> {
        if inner(register) || register == "_PC" {
            return Ok(());
        }
        match place(register, field)? {
            Place::General(number) => {
                let name = value.atom().ok_or_else(|| format!("読んだ値が名前でない: {value:?}"))?;
                let last = self.lines.last_mut().filter(|last| **last == format!("let {name}: u64 = kani::any();"));
                *last.ok_or_else(|| format!("読んだ値が新しい名前でない: {name}"))? = format!("let {name} = x(cpu, {number});");
            }
            Place::Flag(flag) => {
                let name = inside(value).and_then(Node::atom).ok_or_else(|| format!("読んだ値が名前でない: {value:?}"))?;
                self.scope.declare(name, 1);
                self.lines.push(format!("let {name} = u8::from(cpu.nzcv.{flag});"));
            }
        }
        Ok(())
    }

    /// レジスタへ書く。
    fn write(&mut self, register: &str, field: &Node, value: &Node) -> Result<(), String> {
        if inner(register) {
            return Ok(());
        }
        let place = place(register, field)?;
        let value = if matches!(place, Place::Flag(_)) { inside(value).ok_or_else(|| format!("読めない値 {value:?}"))? } else { value };
        self.writes.push(match (place, self.scope.word(value)?) {
            (Place::General(number), (value, 64)) => format!("set(&mut end, {number}, {});", bare(&value)),
            (Place::Flag(flag), (value, 1)) => format!("end.nzcv.{flag} = {value} == 1;"),
            (_, (_, width)) => return Err(format!("{register} の幅が違う: {width}")),
        });
        Ok(())
    }

    /// 条件が合えば終わりの状態を返すブロック。後で使わない名前の行は書かない。
    fn block(self) -> Vec<String> {
        let mut seen: BTreeSet<String> = self.writes.iter().flat_map(|write| names(write)).map(str::to_owned).collect();
        let mut kept = Vec::new();
        for line in self.lines.into_iter().rev() {
            if line.strip_prefix("let ").and_then(|rest| names(rest).next()).is_some_and(|name| !seen.contains(name)) {
                continue;
            }
            seen.extend(names(&line).map(str::to_owned));
            kept.push(line);
        }
        let mut block = vec!["'path: {".to_owned()];
        block.extend(kept.iter().rev().map(|line| format!("    {line}")));
        block.push("    let mut end = *cpu;".to_owned());
        block.extend(self.writes.iter().map(|line| format!("    {line}")));
        block.extend(["    return Some(end);".to_owned(), "}".to_owned()]);
        block
    }
}

/// レジスタの場所。
enum Place {
    General(u32),
    Flag(char),
}

/// 事象の `register` と `field` の指す場所。
fn place(register: &str, field: &Node) -> Result<Place, String> {
    let number = register.strip_prefix('R').and_then(|number| number.parse().ok()).filter(|_| field.atom() == Some("nil"));
    // `((_ field |N|))`
    let flag = match field.list() {
        [one] if register == "PSTATE" => one.list().get(2).and_then(Node::name).filter(|name| ["N", "Z", "C", "V"].contains(name)).and_then(|name| name.chars().next()),
        _ => None,
    };
    number.map(Place::General).or_else(|| flag.map(|flag| Place::Flag(flag.to_ascii_lowercase()))).ok_or_else(|| format!("知らないレジスタ {register} {field:?}"))
}

/// 一つの欄だけの構造体の値 `(_ struct (|欄| 値))` の値。
fn inside(value: &Node) -> Option<&Node> {
    value.list().get(2)?.list().get(1)
}

/// 語 `word` の記録 `text` の関数。どの経路も結果を書かない語 (割り当ての無い、Undefined の語) には無い。
fn function(word: &Word, text: &str) -> Result<Option<String>, String> {
    let traces = parse(text)?;
    if traces.is_empty() || traces.iter().any(|trace| trace.list().first().and_then(Node::atom) != Some("trace")) {
        return Err(format!("{:08x} {}: Isla が誤りを出した", word.word, word.name));
    }
    let named = |event: &Node, kind: &str| event.list().first().and_then(Node::atom) == Some(kind);
    let result = |event: &Node| named(event, "write-reg") && event.list().get(1).and_then(Node::name).is_some_and(|name| !inner(name));
    if !traces.iter().any(|trace| trace.list().iter().any(result)) {
        return Ok(None);
    }
    let mut lines = vec![format!("/// {}", word.name), format!("fn w{:08x}(cpu: &Cpu) -> Option<Cpu> {{", word.word)];
    for trace in &traces {
        // 命令の始まりまでは、モデルの準備。
        let start = trace.list().iter().position(|event| named(event, "cycle")).ok_or("命令の始まりが無い")?;
        let mut path = Trace::default();
        trace.list().iter().skip(start + 1).try_for_each(|event| path.take(event)).map_err(|why| format!("{:08x} {}: {why}", word.word, word.name))?;
        lines.extend(path.block().into_iter().map(|line| format!("    {line}")));
    }
    lines.extend(["    None".to_owned(), "}".to_owned()]);
    Ok(Some(lines.join("\n")))
}

/// 記録 `records` (`<語>.txt`) から作る spec.rs の中身。
fn spec(words: &[Word], records: &Path) -> Result<String, String> {
    let head = "//! Isla が公式の Arm の Sail のモデルから導いた、命令の語ごとの終わりの状態。\n//!\n//! `arm64-oracle spec` (checks/arm64-oracle) が書き出す。手で直さない。\n\nuse super::{agree, data, set, signed, x};\nuse crate::state::Cpu;";
    let mut parts = vec![head.to_owned()];
    let mut groups: BTreeMap<usize, Vec<String>> = BTreeMap::new();
    let mut unassigned = Vec::new();
    for word in words {
        let number = word.word;
        if let Some(function) = function(word, &read(&records.join(format!("{number:08x}.txt")))?)? {
            groups.entry(word.group).or_default().push(format!("    agree(start, const {{ data({number:#010x}) }}, w{number:08x});"));
            parts.push(function);
        } else {
            unassigned.push(format!("    {number:#010x},"));
        }
    }
    parts.extend(groups.iter().filter_map(|(group, members)| Some(format!("pub(super) fn {}(start: &Cpu) {{\n{}\n}}", GROUPS.get(*group)?, members.join("\n")))));
    parts.push(format!("/// 命令の種類の形に合うが、公式のモデルが何もせずに拒む語。\npub(super) const UNASSIGNED: [u32; {}] = [\n{}\n];", unassigned.len(), unassigned.join("\n")));
    Ok(parts.join("\n\n") + "\n")
}

/// Isla で全ての語の式を導き、spec.rs を書く。
///
/// libz3 の開発用のファイルが要り、4 CPU で 15 分ほどかかる。語ごとの記録は残るので、止めても続きから始められる。
pub fn write_spec(root: &Path) -> Result<(), String> {
    let place = root.join("target/arm64-isla");
    let records = place.join("records");
    let (isla, model) = (place.join("isla"), place.join("model.ir"));
    let config = place.join("model.toml");
    made(&place, &format!("{} {}", ISLA.revision, MODEL.revision), || {
        ISLA.fetch(&isla)?;
        MODEL.fetch(&place.join("snapshots"))?;
        run(Command::new("cargo").args(["build", "--release", "--locked", "--bin", "isla-footprint"]).current_dir(&isla).env_remove("CARGO_TARGET_DIR"))?;
        let unpacked = output(Command::new("gzip").arg("-dc").arg(place.join("snapshots/armv9p4.ir.gz")))?;
        std::fs::write(&model, unpacked).map_err(at(&model))?;
        // 命令は語で渡すので、Isla が起動の時に探すアセンブラなどは使わない。
        let settings: String = read(&isla.join("configs/armv9p4.toml"))?.split_inclusive('"').map(|part| if part.starts_with("aarch64-linux-gnu-") { "true\"" } else { part }).collect();
        write(&config, &settings)?;
        std::fs::create_dir_all(&records).map_err(at(&records))
    })?;
    let words = words(root)?;
    let record = |word: &Word| {
        let path: PathBuf = records.join(format!("{:08x}.txt", word.word));
        if path.is_file() {
            return Ok(());
        }
        let mut footprint = Command::new(isla.join("target/release/isla-footprint"));
        footprint.arg("-A").arg(&model).arg("-C").arg(&config).args(["-T", "1", "-e", "big", "-x", "-s", "--simplify-registers", "--hide", "-i", &format!("{:08x}", word.word)]);
        // 足し算とフラグ、条件の判定は、経路を分けずに一つの式にする (-L)。
        let trace = output(footprint.args(["-L", "AddWithCarry", "-L", "ConditionHolds"]))?;
        std::fs::write(&path, trace).map_err(at(&path))
    };
    each(&words, record)?;
    write(&root.join(SPEC), &spec(&words, &records)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_trace_becomes_a_function() {
        let trace = "(trace\n  (define-enum |A| 1 (|b|))\n  (cycle)\n  (declare-const v1 (_ BitVec 64))\n  (read-reg |R1| nil v1)\n  (define-const v2 (bvadd v1 #x0000000000000001)) ; model.sail 1:2\n  (define-const v3 ((_ extract 63 63) v2))\n  (assert (= v2 v1))\n  (write-reg |R0| nil v2)\n  (write-reg |PSTATE| ((_ field |N|)) (_ struct (|N| v3)))\n  (write-reg |SEE| nil v2))\n";
        let word = Word { group: 0, name: "ADD".to_owned(), word: 0x1234 };
        let wanted = "/// ADD\nfn w00001234(cpu: &Cpu) -> Option<Cpu> {\n    'path: {\n        let v1 = x(cpu, 1);\n        let v2 = v1.wrapping_add(0x1_u64);\n        let v3 = ((v2 >> 63) as u8) & 0x1_u8;\n        if !(v2 == v1) { break 'path; }\n        let mut end = *cpu;\n        set(&mut end, 0, v2);\n        end.nzcv.n = v3 == 1;\n        return Some(end);\n    }\n    None\n}";
        assert_eq!(function(&word, trace).unwrap().as_deref(), Some(wanted));
        // 真偽値にも名前が付く (ADDS の Z)。
        let named = "(trace (cycle) (declare-const v1 (_ BitVec 64)) (read-reg |R1| nil v1) (define-const v2 (= v1 #x0000000000000000)) (define-const v3 (ite v2 #b1 #b0)) (write-reg |PSTATE| ((_ field |Z|)) (_ struct (|Z| v3))))";
        let named = function(&word, named).unwrap().unwrap();
        assert!(named.contains("let v2 = v1 == 0x0_u64;") && named.contains("let v3 = if v2 { 0x1_u8 } else { 0x0_u8 };"), "{named}");
        assert_eq!(function(&word, "(trace (cycle) (write-reg |SEE| nil #x00))"), Ok(None));
        assert!(function(&word, "(trace (cycle) (read-mem v1) (write-reg |R0| nil #x0000000000000000))").is_err());
        assert!(function(&word, "(error)").is_err());
    }

    #[test]
    fn every_integer_instruction_has_a_group_or_a_reason() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let words = words(&root).unwrap();
        // 置いてある式の語と同じ。
        let kept = read(&root.join(SPEC)).unwrap();
        for Word { word, .. } in &words {
            assert!(kept.contains(&format!("fn w{word:08x}(")) || kept.contains(&format!("    {word:#010x},")), "{word:08x}");
        }
        assert_eq!(kept.matches("agree(start").count() + kept.lines().filter(|line| line.starts_with("    0x")).count(), words.len());
    }
}
