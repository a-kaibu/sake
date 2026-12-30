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

use core::ops::Range;
use core::num::NonZeroU64;
use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;

use crate::event::{Missing, Timed};
use crate::jit::{BlockExit, Tier};
use crate::{Frame, Guest};

pub mod timeline;
mod read;
pub use read::{ReadError, word};
use read::{read_meta, read_row, read_block, read_stat, read_missing};
mod names;
pub use names::Names;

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
    #[must_use]
    pub fn exits(&self, exit: BlockExit) -> u64 {
        self.exits.get(exit.index()).copied().absent(Absent::PastEnd, 0)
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

impl Profile {
    /// 全ての行の自分だけの時間の和 (記録の全体の時間)。
    ///
    /// # 契約
    /// - 後: 全ての行の自分だけの時間の和 (上は飽和) @test(nested_frames_add_up_to_their_parent)
    #[must_use]
    pub fn total_ns(&self) -> u64 {
        self.rows.iter().fold(0u64, |sum, row| sum.saturating_add(row.self_ns))
    }

    /// 全ての行のゲストの命令の和。
    ///
    /// # 契約
    /// - 後: 全ての行のゲストの命令の和 (上は飽和) @test(any_frame_sequence_keeps_time_and_steps)
    #[must_use]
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
        let sampling = self.meta.sampling.map(NonZeroU64::get).absent(Absent::Omitted, 0);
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

/// 書き出しで区切りに使う文字 (`;`・タブ・改行) を `_` にした名前。
///
/// # 契約
/// - 後: `;`・タブ・改行を `_` にした名前。空なら `_` @test(any_profile_is_read_back_as_written)
#[must_use]
pub fn clean(name: &str) -> String {
    let cleaned: String = name.chars().map(|c| if matches!(c, ';' | '\t' | '\n' | '\r') { '_' } else { c }).collect();
    if cleaned.is_empty() { "_".to_owned() } else { cleaned }
}

