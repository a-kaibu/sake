//! 解読を、Arm の機械可読の仕様から作った命令の形の表 (encodings.tsv) と突き合わせる。

use sake_arm64::decode::decode;

use crate::numbers::Numbers;

/// 命令の形の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Present,
    Absent,
}

/// 命令の一つの形。
struct Encoding {
    name: &'static str,
    mask: u32,
    bits: u32,
    kind: Kind,
}

impl Encoding {
    const fn matches(&self, word: u32) -> bool {
        word & self.mask == self.bits
    }
}

fn encodings() -> Vec<Encoding> {
    include_str!("encodings.tsv")
        .lines()
        .filter(|line| !line.starts_with('#'))
        .map(|line| {
            let mut columns = line.split('\t');
            let (name, form, kind) = (columns.next().unwrap(), columns.next().unwrap(), columns.next().unwrap());
            let bits = |one: &str| u32::from_str_radix(&form.replace('x', one), 2).unwrap();
            let kind = match kind {
                "present" => Kind::Present,
                "absent" => Kind::Absent,
                other => panic!("知らない種類 {other}"),
            };
            Encoding { name, mask: !(bits("1") ^ bits("0")), bits: bits("0"), kind }
        })
        .collect()
}

/// CPU にはあるが、利用者のコード (EL0) では未定義になる形と、未定義と決まっている形 (UDF)。
const PRIVILEGED: [&str; 10] = [
    "DCPS1_DC_exception",
    "DCPS2_DC_exception",
    "DCPS3_DC_exception",
    "DRPS_64E_branch_reg",
    "ERET_64E_branch_reg",
    "HLT_EX_exception",
    "HVC_EX_exception",
    "MSR_SI_pstate",
    "SMC_EX_exception",
    "UDF_only_perm_undef",
];

/// 欄がシステムレジスタや操作の名前で、EL0 で使えるものがごく僅かな形。受け取る名前は oracle が確かめる。
const NAMED: [&str; 4] = ["MRS_RS_systemmove", "MSR_SR_systemmove", "SYSL_RC_systeminstrs", "SYS_CR_systeminstrs"];

/// 形ごとに残りのビットを変えた語を作り、この CPU にある形だけを受け取ることを確かめる。欄の値による未定義は、
/// モデルの記録 (oracle) が確かめる。
#[test]
fn every_encoding_of_the_architecture_is_accepted_or_refused_as_listed() {
    let table = encodings();
    let present: Vec<_> = table.iter().filter(|encoding| encoding.kind == Kind::Present).collect();
    let mut numbers = Numbers::new(1);
    let mut wrong = Vec::new();
    for encoding in &table {
        let mut accepted = false;
        for _ in 0..60 {
            let free = u32::try_from(numbers.next() >> 32).unwrap() & !encoding.mask;
            let word = encoding.bits | free;
            let Some(inst) = decode(word) else { continue };
            if !present.iter().any(|form| form.matches(word)) {
                wrong.push(format!("{word:08x} ({}) を {inst:?} と解読した", encoding.name));
                break;
            }
            accepted = true;
        }
        // 後の機能の知らせ (BTI など) は、この CPU では何もしない命令として受け取る。
        let expected = encoding.kind == Kind::Present && !PRIVILEGED.contains(&encoding.name);
        if accepted != expected && encoding.kind != Kind::Absent && !NAMED.contains(&encoding.name) {
            wrong.push(format!("{} を {} と解読した", encoding.name, if accepted { "受け取る" } else { "全て拒む" }));
        }
    }
    assert!(table.len() > 2000, "表が {} 行しか無い", table.len());
    assert!(wrong.is_empty(), "{} 件が違う:\n{}", wrong.len(), wrong[..wrong.len().min(60)].join("\n"));
}
