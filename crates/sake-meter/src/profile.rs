//! 集めた記録の書き出しと読み込み。
//!
//! 形式 (`sake-prof 2`) は一行が一つの項目の文章である。最初の二行は版と全体の値で、その後は
//! 行の頭の語で種類が決まる (順は問わない)。
//!
//! ```text
//! sake-prof 2
//! meta unbalanced=0 clock_reads=123 read_cost_ns=25 sampling=10000 dropped=0
//! row 1200 1 0 0 0\t
//! row 53000 4 81234 2048 3\t[段] 実行;[ゲスト] game.exe+0x1a30
//! block 0x401000 o 812 40960 0,800,0,0,12,0\tgame.exe+0x1000
//! stat jit.translated 52
//! missing 1\tuser32.dll\tDrawStateA
//! event 1500000 1000000 frame 65538 640 480
//! ```
//!
//! - `row`: 木の節。根から節までの枠の名前を `;` でつないだ連なりと、その節だけの (内側の枠を除いた)
//!   値: 自分だけの時間 (ナノ秒)、入った回数、実行したゲストの命令、自分だけの確保のバイト数と回数。
//!   連なりの部分はフレームグラフの道具が読む「畳んだ連なり」と同じ書き方。連なりが空の行は根。
//! - `block`: 翻訳したブロックの入口と段ごとの、呼んだ回数・命令の数・返った理由ごとの回数
//!   ([`crate::BlockExit::ALL`] の順) と、入口の位置の名前。
//! - `stat`: 実行全体の数 (翻訳の統括の数など)。
//! - `missing`: 実装していない import (呼ばれて止めたら 1)。
//! - `event`: 時系列の出来事 ([`timeline`])。実時間と仮想の時刻 (ナノ秒) と種類と値。

use core::num::NonZeroU64;
use std::collections::BTreeMap;

use crate::event::{Missing, Timed};
use crate::jit::{BlockExit, Tier};
use crate::{Frame, Guest};

pub mod timeline;

/// 形式の版の行。
pub const HEADER: &str = "sake-prof 2";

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
    /// 上限を超えて捨てた出来事の数。
    pub dropped: u64,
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

/// 翻訳したブロックの入口と段ごとの行。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockRow {
    /// 入口のアドレス。
    pub entry: u64,
    /// 段。
    pub tier: Tier,
    /// 呼んだ回数。
    pub calls: u64,
    /// 実行した命令の数 (つないだ先のブロックを含む)。
    pub steps: u64,
    /// 返った理由ごとの回数 ([`BlockExit::ALL`] の順)。
    pub exits: [u64; 6],
    /// 入口の位置の名前 (`イメージ+0x位置`)。
    pub place: String,
}

impl BlockRow {
    /// 返った理由 `exit` の回数。
    ///
    /// # 契約
    /// - 後: 理由 `exit` で返った回数 @test(block_runs_are_summed_per_entry_and_tier)
    ///
    /// 篩型で絞らない: 回数は任意の値 (添字は整数ではなく種類 `BlockExit` で渡す)
    #[must_use]
    #[flux_rs::spec(fn(&BlockRow, BlockExit) -> u64)]
    pub fn exits(&self, exit: BlockExit) -> u64 {
        self.exits.get(exit.index()).copied().unwrap_or(0)
    }
}

/// 集めた記録。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Profile {
    /// 全体についての値。
    pub meta: Meta,
    /// 節ごとの行。
    pub rows: Vec<Row>,
    /// 翻訳したブロックの行 (命令の多い順)。
    pub blocks: Vec<BlockRow>,
    /// 実行全体の数 (名前の順)。
    pub stats: Vec<(String, u64)>,
    /// 実装していない import (名前の順)。
    pub missing: Vec<Missing>,
    /// 時系列の出来事 (起きた順)。
    pub timeline: Vec<Timed>,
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
    /// - 後: 全ての行の自分だけの時間の和 (上は飽和) @test(nested_frames_add_up_to_their_parent)
    ///
    /// 篩型で絞らない: 飽和する和は上限までの任意の値 (行の数も時間も呼ぶ側次第)
    #[must_use]
    #[flux_rs::spec(fn(&Profile) -> u64)]
    pub fn total_ns(&self) -> u64 {
        self.rows.iter().fold(0u64, |sum, row| sum.saturating_add(row.self_ns))
    }

    /// 全ての行のゲストの命令の和。
    ///
    /// # 契約
    /// - 後: 全ての行のゲストの命令の和 (上は飽和) @test(any_frame_sequence_keeps_time_and_steps)
    ///
    /// 篩型で絞らない: 飽和する和は上限までの任意の値
    #[must_use]
    #[flux_rs::spec(fn(&Profile) -> u64)]
    pub fn total_steps(&self) -> u64 {
        self.rows.iter().fold(0u64, |sum, row| sum.saturating_add(row.steps))
    }

    /// `sake-prof 2` の文章にする。
    ///
    /// # 契約
    /// - 後: 版の行、全体の行、節・ブロック・数・import・出来事の行の文章 ([`Profile::read`] が同じ記録に読み戻す) @test(any_profile_is_read_back_as_written)
    #[must_use]
    pub fn write(&self) -> String {
        let mut text = String::new();
        let sampling = self.meta.sampling.map_or(0, NonZeroU64::get);
        let meta = self.meta;
        text.push_str(&format!("{HEADER}\n"));
        text.push_str(&format!("meta unbalanced={} clock_reads={} read_cost_ns={} sampling={sampling} dropped={}\n", meta.unbalanced, meta.clock_reads, meta.read_cost_ns, meta.dropped));
        for row in &self.rows {
            let stack: Vec<String> = row.stack.iter().map(|name| clean(name)).collect();
            text.push_str(&format!("row {} {} {} {} {}\t{}\n", row.self_ns, row.calls, row.steps, row.alloc_bytes, row.allocs, stack.join(";")));
        }
        for block in &self.blocks {
            let exits: Vec<String> = block.exits.iter().map(u64::to_string).collect();
            text.push_str(&format!("block {:#x} {} {} {} {}\t{}\n", block.entry, block.tier.letter(), block.calls, block.steps, exits.join(","), clean(&block.place)));
        }
        for (key, value) in &self.stats {
            text.push_str(&format!("stat {} {value}\n", word(key)));
        }
        for missing in &self.missing {
            text.push_str(&format!("missing {}\t{}\t{}\n", u8::from(missing.called), clean(&missing.module), clean(&missing.symbol)));
        }
        for timed in &self.timeline {
            text.push_str(&format!("{}\n", timeline::write(timed)));
        }
        text
    }

    /// `sake-prof 2` の文章を読む。
    ///
    /// # Errors
    ///
    /// 版の行が違う、全体の行が無いか読めない、読めない行がある。
    ///
    /// # 契約
    /// - 拒む: 版の行が違う、全体の行が無いか読めない、知らない行か読めない値の行があれば、その行と理由
    /// - 後: 文章の記録 @test(any_profile_is_read_back_as_written) @test(a_broken_profile_names_its_line)
    pub fn read(text: &str) -> Result<Profile, ReadError> {
        let mut lines = text.lines().enumerate().map(|(index, line)| (index.saturating_add(1), line));
        match lines.next() {
            Some((_, HEADER)) => {}
            Some(_) | None => return Err(ReadError { line: 1, why: "版の行 (sake-prof 2) が無い" }),
        }
        let (line, meta) = lines.next().ok_or(ReadError { line: 2, why: "全体の行 (meta) が無い" })?;
        let meta = read_meta(meta).ok_or(ReadError { line, why: "全体の行 (meta) が読めない" })?;
        let mut profile = Profile { meta, ..Profile::default() };
        for (line, text) in lines {
            let (kind, _) = text.split_once(' ').ok_or(ReadError { line, why: "種類の語が無い" })?;
            let read = match kind {
                "row" => read_row(text).map(|row| profile.rows.push(row)),
                "block" => read_block(text).map(|block| profile.blocks.push(block)),
                "stat" => read_stat(text).map(|stat| profile.stats.push(stat)),
                "missing" => read_missing(text).map(|missing| profile.missing.push(missing)),
                "event" => timeline::read(text).map(|timed| profile.timeline.push(timed)),
                _ => return Err(ReadError { line, why: "知らない種類の行" }),
            };
            read.ok_or(ReadError { line, why: "行の値が読めない" })?;
        }
        Ok(profile)
    }
}

/// 全体の行を読む。
///
/// # 契約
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
        dropped: take(&mut fields, "dropped")?,
    };
    fields.is_empty().then_some(meta)
}

/// 節の行を読む。
///
/// # 契約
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

/// ブロックの行を読む。
///
/// # 契約
/// - 拒む: `block` で始まらない、値が読めない・足りない・多い、名前の区切り (タブ) が無ければ `None`
/// - 後: ブロックの行
fn read_block(line: &str) -> Option<BlockRow> {
    let (values, place) = line.strip_prefix("block ")?.split_once('\t')?;
    let mut fields = values.split(' ');
    let entry = u64::from_str_radix(fields.next()?.strip_prefix("0x")?, 16).ok()?;
    let mut letters = fields.next()?.chars();
    let tier = Tier::from_letter(letters.next()?)?;
    if letters.next().is_some() {
        return None;
    }
    let calls = fields.next()?.parse().ok()?;
    let steps = fields.next()?.parse().ok()?;
    let mut exits = [0u64; 6];
    let mut parts = fields.next()?.split(',');
    for slot in &mut exits {
        *slot = parts.next()?.parse().ok()?;
    }
    if parts.next().is_some() || fields.next().is_some() || place.is_empty() {
        return None;
    }
    Some(BlockRow { entry, tier, calls, steps, exits, place: place.to_owned() })
}

/// 数の行を読む。
///
/// # 契約
/// - 拒む: `stat` で始まらない、名前と値の二つでない、値が読めなければ `None`
/// - 後: 名前と値
///
/// 篩型で絞らない: 読んだ値は行の文章に応じた任意の値
#[flux_rs::spec(fn(&str) -> Option<(String, u64)>)]
fn read_stat(line: &str) -> Option<(String, u64)> {
    let mut fields = line.strip_prefix("stat ")?.split(' ');
    let key = fields.next().filter(|key| !key.is_empty())?.to_owned();
    let value = fields.next()?.parse().ok()?;
    fields.next().is_none().then_some((key, value))
}

/// 実装していない import の行を読む。
///
/// # 契約
/// - 拒む: `missing` で始まらない、呼ばれた印が 0 か 1 でない、名前が二つでなければ `None`
/// - 後: 実装していない import
fn read_missing(line: &str) -> Option<Missing> {
    let mut fields = line.strip_prefix("missing ")?.split('\t');
    let called = match fields.next()? {
        "0" => false,
        "1" => true,
        _ => return None,
    };
    let module = fields.next().filter(|name| !name.is_empty())?.to_owned();
    let symbol = fields.next().filter(|name| !name.is_empty())?.to_owned();
    fields.next().is_none().then_some(Missing { module, symbol, called })
}

/// 空白を含まない一語にした名前 (空白・区切りを `_` にする)。
///
/// # 契約
/// - 後: 空白・`;`・タブ・改行を `_` にした名前。空なら `_` @test(any_profile_is_read_back_as_written)
#[must_use]
pub fn word(name: &str) -> String {
    clean(&name.replace(' ', "_"))
}

/// 書き出しで区切りに使う文字 (`;`・タブ・改行) を `_` にした名前。
///
/// # 契約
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
    /// - 後: 基底 `base` のイメージの名前と大きさを覚える (同じ基底なら置き換える) @test(guest_frames_are_named_by_module_and_symbol)
    /// - 変える: self.modules
    ///
    /// 篩型で絞らない: 基底と大きさはゲストの配置に応じた任意の値
    #[flux_rs::spec(fn(&mut Names, &str, u32, u32))]
    pub fn module(&mut self, name: &str, base: u32, size: u32) {
        self.modules.insert(base, (name.to_owned(), size));
    }

    /// 関数の名前を覚える。
    ///
    /// # 契約
    /// - 後: アドレス `addr` の名前を覚える (同じアドレスなら置き換える) @test(guest_frames_are_named_by_module_and_symbol)
    /// - 変える: self.symbols
    ///
    /// 篩型で絞らない: アドレスはゲストの配置に応じた任意の値
    #[flux_rs::spec(fn(&mut Names, u32, &str))]
    pub fn symbol(&mut self, addr: u32, name: &str) {
        self.symbols.insert(addr, name.to_owned());
    }

    /// アドレスを含むイメージの中の位置 (`名前+0x位置`)。どのイメージにも無ければ `0x番地`。
    ///
    /// # 契約
    /// - 後: `addr` を含むイメージがあれば `名前+0x位置`、無ければ `0x番地` @test(guest_frames_are_named_by_module_and_symbol)
    ///
    /// 篩型で絞らない: 番地は全ての値を受け付ける (どのイメージにも無ければ番地のまま書く)
    #[must_use]
    #[flux_rs::spec(fn(&Names, u64) -> String)]
    pub fn place(&self, addr: u64) -> String {
        let known = u32::try_from(addr).ok().and_then(|addr| self.modules.range(..=addr).next_back().map(|(base, named)| (addr.wrapping_sub(*base), named)));
        match known {
            Some((at, (name, size))) if at < *size => format!("{name}+{at:#x}"),
            Some(_) | None => format!("{addr:#010x}"),
        }
    }

    /// 枠の名前 (種類の印と名前)。
    ///
    /// # 契約
    /// - 後: 種類の印 (`[段]`・`[API]`・`[入口]`・`[kome]`・`[ゲスト]`・`[参照実行]`) と名前。ゲストの関数は export の名前があれば `イメージ!名前`、無ければイメージの中の位置 @test(frame_names_are_distinct_and_read_back) @test(guest_frames_are_named_by_module_and_symbol)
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
                None => format!("[ゲスト] {}", self.place(addr.into())),
            },
            Frame::Guest(Guest::Called(ret)) => format!("[ゲスト] ?({} から間接)", self.place(ret.into())),
            Frame::Guest(Guest::Page(page)) => format!("[ゲスト] 頁 {}", self.place(page.into())),
            Frame::Fallback(why) => format!("[参照実行] {}", why.name()),
        };
        clean(&name)
    }
}
