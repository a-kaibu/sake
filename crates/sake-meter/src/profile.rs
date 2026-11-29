//! 集めた木の書き出しと読み込み。
//!
//! 形式 (`sake-prof 1`) は一行が一つの項目の文章である。行は、根から節までの枠の名前を `;` で
//! つないだ連なりと、その節だけの (内側の枠を除いた) 値を持つ。連なりの部分は、フレームグラフの
//! 道具が読む「畳んだ連なり」(folded stacks) と同じ書き方である。
//!
//! ```text
//! sake-prof 1
//! meta unbalanced=0 clock_reads=123 read_cost_ns=25 sampling=10000
//! row 1200 1 0 0 0\t
//! row 53000 4 81234 2048 3\t[段] 実行;[ゲスト] game.exe+0x1a30
//! ```
//!
//! `row` の値は順に、自分だけの時間 (ナノ秒)、入った回数、実行したゲストの命令、自分だけの確保の
//! バイト数と回数。連なりが空の行は根 (どの枠の中でもなかった時間)。

use core::fmt::Write as _;
use core::num::NonZeroU64;
use std::collections::BTreeMap;

use crate::{Frame, Guest};

/// 形式の版の行。
pub const HEADER: &str = "sake-prof 1";

/// 枠の名前の区切り。
pub const SEPARATOR: char = ';';

/// 記録の全体についての値。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Meta {
    /// 閉じ忘れた枠と、既に閉じた札の数 (計測点の誤り。0 でなければ時間の割り振りが崩れている)。
    pub unbalanced: u64,
    /// 時計を読んだ回数。
    pub clock_reads: u64,
    /// 一度時計を読む時間の見積もり (ナノ秒)。`clock_reads` と掛けると計測そのものの費用の見積もり。
    pub read_cost_ns: u64,
    /// ゲストの呼び出しの連なりの標本を取った命令の間隔。
    pub sampling: Option<NonZeroU64>,
}

/// 一つの節の行。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Row {
    /// 根からの枠の名前 (根は空)。
    pub stack: Vec<String>,
    /// 内側の枠を除いた時間 (ナノ秒)。
    pub self_ns: u64,
    /// 入った回数。
    pub calls: u64,
    /// この節で実行したゲストの命令。
    pub steps: u64,
    /// 内側の枠を除いた確保のバイト数。
    pub alloc_bytes: u64,
    /// 内側の枠を除いた確保の回数。
    pub allocs: u64,
}

/// 集めた木。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Profile {
    /// 全体についての値。
    pub meta: Meta,
    /// 節ごとの行。
    pub rows: Vec<Row>,
}

/// 読めない記録の理由。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadError {
    /// 行の番号 (1 から)。
    pub line: usize,
    /// 理由。
    pub why: &'static str,
}

impl core::fmt::Display for ReadError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{} 行目: {}", self.line, self.why)
    }
}

impl Profile {
    /// 全ての行の自分だけの時間の和 (記録の全体の時間)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 全ての行の自分だけの時間の和 (上は飽和) @test(nested_frames_add_up_to_their_parent)
    #[must_use]
    pub fn total_ns(&self) -> u64 {
        self.rows.iter().fold(0u64, |sum, row| sum.saturating_add(row.self_ns))
    }

    /// 全ての行のゲストの命令の和。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 全ての行のゲストの命令の和 (上は飽和) @test(any_frame_sequence_keeps_time_and_steps)
    #[must_use]
    pub fn total_steps(&self) -> u64 {
        self.rows.iter().fold(0u64, |sum, row| sum.saturating_add(row.steps))
    }

    /// `sake-prof 1` の文章にする。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 版の行、全体の行、節ごとの行の文章 ([`Profile::read`] が同じ記録に読み戻す) @test(any_profile_is_read_back_as_written)
    #[must_use]
    pub fn write(&self) -> String {
        let mut text = String::new();
        let sampling = self.meta.sampling.map_or(0, NonZeroU64::get);
        let meta = self.meta;
        let _ = writeln!(text, "{HEADER}");
        let _ = writeln!(text, "meta unbalanced={} clock_reads={} read_cost_ns={} sampling={sampling}", meta.unbalanced, meta.clock_reads, meta.read_cost_ns);
        for row in &self.rows {
            let stack: Vec<String> = row.stack.iter().map(|name| clean(name)).collect();
            let _ = writeln!(text, "row {} {} {} {} {}\t{}", row.self_ns, row.calls, row.steps, row.alloc_bytes, row.allocs, stack.join(";"));
        }
        text
    }

    /// `sake-prof 1` の文章を読む。
    ///
    /// # Errors
    ///
    /// 版の行が違う、全体の行が無いか読めない、読めない行がある。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 版の行が違う、全体の行が無いか読めない、知らない行か読めない値の行があれば、その行と理由
    /// - 後: 文章の記録 @test(any_profile_is_read_back_as_written) @test(a_broken_profile_names_its_line)
    pub fn read(text: &str) -> Result<Profile, ReadError> {
        let mut lines = text.lines().enumerate().map(|(index, line)| (index.saturating_add(1), line));
        match lines.next() {
            Some((_, HEADER)) => {}
            Some(_) | None => return Err(ReadError { line: 1, why: "版の行 (sake-prof 1) が無い" }),
        }
        let (line, meta) = lines.next().ok_or(ReadError { line: 2, why: "全体の行 (meta) が無い" })?;
        let meta = read_meta(meta).ok_or(ReadError { line, why: "全体の行 (meta) が読めない" })?;
        let mut rows = Vec::new();
        for (line, text) in lines {
            rows.push(read_row(text).ok_or(ReadError { line, why: "節の行 (row) が読めない" })?);
        }
        Ok(Profile { meta, rows })
    }
}

/// 全体の行を読む。
///
/// # 契約
/// - 前: なし
/// - 拒む: `meta` で始まらない、欄が足りない・多い・読めなければ `None`
/// - 後: 全体の値
fn read_meta(line: &str) -> Option<Meta> {
    let rest = line.strip_prefix("meta ")?;
    let mut fields = BTreeMap::new();
    for field in rest.split(' ') {
        let (key, value) = field.split_once('=')?;
        if fields.insert(key, value.parse::<u64>().ok()?).is_some() {
            return None;
        }
    }
    let take = |fields: &mut BTreeMap<&str, u64>, key: &str| fields.remove(key);
    let meta = Meta {
        unbalanced: take(&mut fields, "unbalanced")?,
        clock_reads: take(&mut fields, "clock_reads")?,
        read_cost_ns: take(&mut fields, "read_cost_ns")?,
        sampling: NonZeroU64::new(take(&mut fields, "sampling")?),
    };
    fields.is_empty().then_some(meta)
}

/// 節の行を読む。
///
/// # 契約
/// - 前: なし
/// - 拒む: `row` で始まらない、値が五つでない・読めない、連なりの区切り (タブ) が無ければ `None`
/// - 後: 節の行
fn read_row(line: &str) -> Option<Row> {
    let rest = line.strip_prefix("row ")?;
    let (values, stack) = rest.split_once('\t')?;
    let mut numbers = values.split(' ').map(|value| value.parse::<u64>().ok());
    let mut next = || numbers.next().flatten();
    let row = Row {
        self_ns: next()?,
        calls: next()?,
        steps: next()?,
        alloc_bytes: next()?,
        allocs: next()?,
        stack: if stack.is_empty() { Vec::new() } else { stack.split(SEPARATOR).map(str::to_owned).collect() },
    };
    if numbers.next().is_some() || row.stack.iter().any(String::is_empty) {
        return None;
    }
    Some(row)
}

/// 書き出しで区切りに使う文字 (`;`・タブ・改行) を `_` にした名前。
///
/// # 契約
/// - 前: なし
/// - 後: `;`・タブ・改行を `_` にした名前。空なら `_` @test(any_profile_is_read_back_as_written)
#[must_use]
pub fn clean(name: &str) -> String {
    let cleaned: String = name.chars().map(|c| if matches!(c, ';' | '\t' | '\n' | '\r') { '_' } else { c }).collect();
    if cleaned.is_empty() { "_".to_owned() } else { cleaned }
}

/// ゲストのイメージと関数の名前。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Names {
    /// 基底から、(名前, バイト数)。
    modules: BTreeMap<u32, (String, u32)>,
    /// アドレスから名前。
    symbols: BTreeMap<u32, String>,
}

impl Names {
    /// イメージを覚える。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 基底 `base` のイメージの名前と大きさを覚える (同じ基底なら置き換える) @test(guest_frames_are_named_by_module_and_symbol)
    /// - 変える: self.modules
    pub fn module(&mut self, name: &str, base: u32, size: u32) {
        self.modules.insert(base, (name.to_owned(), size));
    }

    /// 関数の名前を覚える。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: アドレス `addr` の名前を覚える (同じアドレスなら置き換える) @test(guest_frames_are_named_by_module_and_symbol)
    /// - 変える: self.symbols
    pub fn symbol(&mut self, addr: u32, name: &str) {
        self.symbols.insert(addr, name.to_owned());
    }

    /// アドレスを含むイメージの中の位置 (`名前+0x位置`)。どのイメージにも無ければ `0x番地`。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: `addr` を含むイメージがあれば `名前+0x位置`、無ければ `0x番地` @test(guest_frames_are_named_by_module_and_symbol)
    #[must_use]
    pub fn place(&self, addr: u32) -> String {
        match self.modules.range(..=addr).next_back() {
            Some((base, (name, size))) if addr.wrapping_sub(*base) < *size => format!("{name}+{:#x}", addr.wrapping_sub(*base)),
            Some(_) | None => format!("{addr:#010x}"),
        }
    }

    /// 枠の名前 (種類の印と名前)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 種類の印 (`[段]`・`[API]`・`[入口]`・`[kome]`・`[ゲスト]`) と名前。ゲストの関数は export の名前があれば `イメージ!名前`、無ければイメージの中の位置 @test(frame_names_are_distinct_and_read_back) @test(guest_frames_are_named_by_module_and_symbol)
    #[must_use]
    pub fn label(&self, frame: Frame) -> String {
        let name = match frame {
            Frame::Phase(phase) => format!("[段] {}", phase.name()),
            Frame::Api { module, name } => format!("[API] {module}!{name}"),
            Frame::Gate(gate) => format!("[入口] {}", gate.name()),
            Frame::Kome(op) => format!("[kome] {}", op.name()),
            Frame::Guest(Guest::Entry(addr)) => match self.symbols.get(&addr) {
                Some(symbol) => {
                    let module = self.modules.range(..=addr).next_back().map_or("?", |(_, (name, _))| name.as_str());
                    format!("[ゲスト] {module}!{symbol}")
                }
                None => format!("[ゲスト] {}", self.place(addr)),
            },
            Frame::Guest(Guest::Called(ret)) => format!("[ゲスト] ?({} から間接)", self.place(ret)),
            Frame::Guest(Guest::Page(page)) => format!("[ゲスト] 頁 {}", self.place(page)),
        };
        clean(&name)
    }
}
