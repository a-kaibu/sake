//! Arm64 の命令の形の表 (crates/sake-arm64/tests/arm64/encodings.tsv)。
//!
//! 一行は、名前・32 ビットの形 (0・1・x)・種類。種類は、この CPU (Armv8.0-A と CRC32・LSE・AES・PMULL・SHA1・SHA256) にある `present` か、後の機能の命令の `absent` (この CPU では
//! 未定義か、知らせの番号なら何もしない)。SVE と SME (上の op0 が丸ごと空く) は、形が多く、全て absent なので載せない。
//!
//! 表は、Arm の機械可読の仕様 (AARCHMRS の Instructions.json) から `arm64-oracle encodings` が作る。

use std::collections::BTreeSet;
use std::path::Path;

use sake_guestbuild::tool::read;
use serde_json::Value;

/// リポジトリの頂から見た表。
pub const TABLE: &str = "crates/sake-arm64/tests/arm64/encodings.tsv";
/// この CPU にある機能。
const PRESENT: [&str; 8] = ["FEAT_AdvSIMD", "FEAT_FP", "FEAT_CRC32", "FEAT_LSE", "FEAT_AES", "FEAT_PMULL", "FEAT_SHA1", "FEAT_SHA256"];
const LEFT_OUT: [&str; 3] = ["sve", "sme", "mortlach"];
/// Arm が仕様の写しに求める知らせ。
const NOTICE: &str = include_str!("../arm-notice.txt");

/// この CPU にある命令の (名前, 形)。
pub fn present(root: &Path) -> Result<Vec<(String, String)>, String> {
    let row = |line: &str| {
        let mut fields = line.split('\t');
        let (name, form, kind) = (fields.next()?, fields.next()?, fields.next()?);
        (kind == "present").then(|| (name.to_owned(), form.to_owned()))
    };
    Ok(read(&root.join(TABLE))?.lines().filter(|line| !line.starts_with('#')).filter_map(row).collect())
}

/// `node` の欄 `key` の文字列。
fn text<'a>(node: &'a Value, key: &str) -> Result<&'a str, String> {
    node.get(key).and_then(Value::as_str).ok_or_else(|| format!("{key} が無い: {:.200}", node.to_string()))
}

/// 条件が調べる機能の名前 (機能を調べる式でなければ無い)。
fn feature(node: &Value) -> Option<&str> {
    let named = node.get("_type")? == "AST.Function" && node.get("name")? == "IsFeatureImplemented";
    if named { node.pointer("/arguments/0/value")?.as_str() } else { None }
}

/// 条件のどこかが機能を調べるか。
fn features(node: &Value) -> bool {
    feature(node).is_some() || ["left", "right", "expr"].iter().filter_map(|key| node.get(key)).any(features)
}

/// この CPU で条件が成り立ちうるか。欄の値による条件は、成り立つ値があるものとする。
fn possible(node: &Value) -> Result<bool, String> {
    if let Some(name) = feature(node) {
        return Ok(PRESENT.contains(&name));
    }
    let side = |key: &str| node.get(key).ok_or_else(|| format!("{key} が無い: {:.200}", node.to_string())).and_then(possible);
    match (text(node, "_type")?, node.get("op").and_then(Value::as_str)) {
        ("AST.Bool", _) => node.get("value").and_then(Value::as_bool).ok_or_else(|| "AST.Bool の値が無い".to_owned()),
        ("AST.BinaryOp", Some("&&")) => Ok(side("left")? && side("right")?),
        ("AST.BinaryOp", Some("||")) => Ok(side("left")? || side("right")?),
        _ if features(node) => Err(format!("読み方の決まっていない条件: {:.200}", node.to_string())),
        _ => Ok(true),
    }
}

/// `node` の下の全ての命令の行を `rows` に足す。`form` は親までに決まったビット、`present` は親までの条件が成り立ちうるか。
fn gather(node: &Value, mut form: [char; 32], mut present: bool, rows: &mut BTreeSet<String>) -> Result<(), String> {
    for value in node.pointer("/encoding/values").and_then(Value::as_array).into_iter().flatten() {
        let number = |key: &str| value.pointer(key).and_then(Value::as_u64).and_then(|number| usize::try_from(number).ok());
        let range = number("/range/start").zip(number("/range/width"));
        let fixed = value.pointer("/value/value").and_then(Value::as_str);
        let (Some((start, width)), Some(fixed)) = (range, fixed) else { return Err(format!("形の読めない欄: {value}")) };
        let bits = form.get_mut(32 - start - width..32 - start).ok_or_else(|| format!("32 ビットに収まらない欄: {value}"))?;
        // 「こうあるべき」のビット (should_be_mask) も、公式の擬似コードは違えば未定義にする。
        for (bit, fixed) in bits.iter_mut().zip(fixed.trim_matches('\'').chars()).filter(|(_, fixed)| matches!(fixed, '0' | '1')) {
            *bit = fixed;
        }
    }
    if let Some(condition) = node.get("condition").filter(|condition| !condition.is_null()) {
        present = possible(condition)? && present;
    }
    if text(node, "_type")? == "Instruction.Instruction" {
        rows.insert(format!("{}\t{}\t{}", text(node, "name")?, form.iter().collect::<String>(), if present { "present" } else { "absent" }));
        return Ok(());
    }
    for child in node.get("children").and_then(Value::as_array).into_iter().flatten() {
        if !LEFT_OUT.contains(&text(child, "name")?) {
            gather(child, form, present, rows)?;
        }
    }
    Ok(())
}

/// 仕様 `spec` (Instructions.json の中身) の与える表。
pub fn table(spec: &str) -> Result<String, String> {
    let spec: Value = serde_json::from_str(spec).map_err(|error| error.to_string())?;
    let about = |at: &str| spec.pointer(at).and_then(Value::as_str).ok_or_else(|| format!("仕様に {at} が無い"));
    let a64 = spec.get("instructions").and_then(Value::as_array).into_iter().flatten().find(|set| set.get("name").is_some_and(|name| name == "A64"));
    let mut rows = BTreeSet::new();
    gather(a64.ok_or("仕様に A64 が無い")?, ['x'; 32], true, &mut rows)?;
    let mut lines = vec![format!("# checks/arm64-oracle が Arm の AARCHMRS ({}、BSD 3-Clause) から作った。手で直さない。", about("/_meta/version/ref")?), format!("# {}", about("/_meta/license/copyright")?)];
    lines.extend(NOTICE.lines().map(|line| format!("# {line}").trim_end().to_owned()));
    lines.push("# 名前<TAB>形 (上のビットから)<TAB>種類".to_owned());
    lines.extend(rows);
    Ok(lines.join("\n") + "\n")
}
