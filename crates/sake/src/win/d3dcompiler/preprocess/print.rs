//! 前処理の答えの文: 行の印と、溜まった `#pragma`。

use super::number;
use super::pragma::{Level, Major, Pragmas};
use super::state::Stop;
use super::token::{Kind, Name, Place, Sources, Token};

/// `#line` の行の、名前の後ろの改行と NUL までの長さの上限。
const LINE_ROOM: usize = 512;
/// `#pragma ruledisable` の行の、改行と NUL までの長さの上限。
const RULE_ROOM: usize = 255;

/// 答えの文を書くもの。
#[derive(Debug, Default)]
pub(super) struct Printer {
    /// 書いた文。
    text: Vec<u8>,
    /// 今いるソースと行。まだ何も書いていなければ `None`。
    at: Option<(Name, u32)>,
    /// 最後に書いた行列の並べ方。
    major: Option<Major>,
    /// 閉じていない `{` の数。
    depth: usize,
    /// 行を始めて、まだ字下げを書いていないか。
    start: bool,
}

/// 名前 `name` の、`"` の中の形。
///
/// # 契約
/// - 後: 先頭より後ろの最初の逆斜線の次も逆斜線なら (無くても) 名前のまま。他は逆斜線を 2 つにし、改行の前に逆斜線を足す @test(sake::guests d3dpremix::the_default_host_matches_windows)
///
/// 篩型で絞らない: 名前はどの値でも
#[flux_rs::spec(fn(&[u8]) -> Vec<u8>)]
pub(super) fn escaped(name: &[u8]) -> Vec<u8> {
    let first = name.iter().skip(1).position(|&byte| byte == b'\\');
    let next = first.and_then(|at| name.get(at.saturating_add(2)));
    if first.is_none() || next == Some(&b'\\') {
        return name.to_vec();
    }
    let mut out = Vec::with_capacity(name.len());
    for &byte in name {
        if matches!(byte, b'\\' | b'\n') {
            out.push(b'\\');
        }
        out.push(byte);
    }
    out
}

/// 名前 `name` の `__FILE__` の文字。
///
/// # 契約
/// - 後: `"` で囲んだ [`escaped`]。そのままの名前なら、逆斜線の数の NUL が後ろに続く @test(sake::guests d3dpremix::the_default_host_matches_windows)
///
/// 篩型で絞らない: 名前はどの値でも
#[flux_rs::spec(fn(&[u8]) -> Vec<u8>)]
pub(super) fn literal(name: &[u8]) -> Vec<u8> {
    let mut out = [b"\"", escaped(name).as_slice(), b"\""].concat();
    let room = name.iter().filter(|&&byte| byte == b'\\').count().saturating_add(name.len()).saturating_add(2);
    out.resize(room.max(out.len()), 0);
    out
}

/// 名前のある `#line` の行。
///
/// # 契約
/// - 拒む: 長すぎれば [`Stop::Long`] @test(sake::guests d3dpremix::the_default_host_matches_windows)
/// - 後: 名前は [`escaped`] の形
///
/// 篩型で絞らない: 番号も名前もどの値でも
#[flux_rs::spec(fn(u32, &[u8]) -> Result<Vec<u8>, Stop>)]
fn heading(line: u32, name: &[u8]) -> Result<Vec<u8>, Stop> {
    let text = [format!("#line {line} \"").as_bytes(), &escaped(name), b"\"\n"].concat();
    if text.len() >= LINE_ROOM { Err(Stop::Long) } else { Ok(text) }
}

impl Printer {
    /// 始めた行に、字下げを書く。
    ///
    /// # 契約
    /// - 後: 閉じていない `{` 1 つに空白 4 つ。行の途中なら何も書かない @test(sake::guests d3dpremix::the_default_host_matches_windows)
    /// - 変える: self.text, self.start
    ///
    /// 篩型で絞らない: 引数が無い
    #[flux_rs::spec(fn(&mut Self))]
    fn indent(&mut self) {
        if core::mem::take(&mut self.start) {
            self.text.extend(core::iter::repeat_n(b' ', self.depth.saturating_mul(4)));
        }
    }

    /// 位置 `place` の行まで進む。
    ///
    /// # 契約
    /// - 拒む: 名前のある印が長すぎれば [`Stop::Long`]
    /// - 後: 次の行なら改行 1 つ、他の行なら `#line` の印、他のソースなら名前も @test(sake::guests d3dpremix::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 今いる行だけ進む
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[flux_rs::spec(fn(&mut Self, &Sources, Place) -> Result<(), Stop>)]
    fn sync(&mut self, sources: &Sources, place: Place) -> Result<(), Stop> {
        let from = self.at.replace((place.name, place.line));
        if from == Some((place.name, place.line)) {
            return Ok(());
        }
        self.indent();
        match from {
            Some((name, line)) if name == place.name => {
                if line.wrapping_add(1) == place.line {
                    self.text.push(b'\n');
                } else {
                    self.text.extend_from_slice(format!("\n#line {}\n", place.line).as_bytes());
                }
            }
            _ => {
                if from.is_some() {
                    self.text.push(b'\n');
                }
                self.text.extend(heading(place.line, sources.named(place.name))?);
            }
        }
        self.start = true;
        Ok(())
    }

    /// 1 行 `line` を書く。
    ///
    /// # 契約
    /// - 後: 今いる行は 1 つ進む
    /// - 変える: self
    ///
    /// 篩型で絞らない: 文はどの値でも
    #[flux_rs::spec(fn(&mut Self, &[&[u8]]))]
    fn line(&mut self, line: &[&[u8]]) {
        for part in line {
            self.text.extend_from_slice(part);
        }
        self.text.push(b'\n');
        if let Some((_, line)) = &mut self.at {
            *line = line.wrapping_add(1);
        }
    }

    /// 字句 `token` を書く。
    ///
    /// # 契約
    /// - 拒む: 印か `#pragma` の行が長すぎれば [`Stop::Long`] @test(sake::guests d3dpremix::the_default_host_matches_windows)
    /// - 後: 行の終わりなら改行、他は溜まった `#pragma` の後ろに文字と空白。行の先頭には字下げが付く @test(sake::guests d3dpremix::the_default_host_matches_windows)
    /// - 変える: self, pragmas
    /// - 失敗: 変えうる self, pragmas — 途中までの文が残る
    ///
    /// 篩型で絞らない: 字句はどの値でも
    #[flux_rs::spec(fn(&mut Self, &Sources, &mut Pragmas, &Token) -> Result<(), Stop>)]
    pub(super) fn token(&mut self, sources: &Sources, pragmas: &mut Pragmas, token: &Token) -> Result<(), Stop> {
        self.sync(sources, token.place)?;
        if token.kind == Kind::Newline {
            self.indent();
            self.line(&[]);
            self.start = true;
            return Ok(());
        }
        if let Some(major) = pragmas.major.take() {
            if self.major.replace(major) != Some(major) {
                let name: &[u8] = match major {
                    Major::Row => b"row_major",
                    Major::Column => b"column_major",
                };
                self.indent();
                self.line(&[b"#pragma pack_matrix(", name, b")"]);
            }
        }
        if let Some(rule) = pragmas.rule.take() {
            let line = [b"#pragma ruledisable \"", rule.as_slice(), b"\""].concat();
            if line.len().saturating_add(2) > RULE_ROOM {
                return Err(Stop::Long);
            }
            self.indent();
            self.line(&[&line]);
        }
        if sources.is(token, b"}") {
            self.depth = self.depth.saturating_sub(1);
        }
        self.indent();
        self.text.extend_from_slice(sources.whole(token.text)?);
        self.text.push(b' ');
        if sources.is(token, b"{") {
            self.depth = self.depth.saturating_add(1);
        }
        Ok(())
    }

    /// 書き終えた文。
    ///
    /// # 契約
    /// - 拒む: 定数の行が長すぎれば [`Stop::Long`] @test(sake::guests d3dprelong::the_default_host_matches_windows)
    /// - 後: 定数と警告の `#pragma` を前に、始めた行の字下げと NUL を後ろに付ける @test(sake::guests d3dpreprag::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 溜まったものはどの値でも
    #[flux_rs::spec(fn(Self, &Pragmas) -> Result<Vec<u8>, Stop>)]
    pub(super) fn finish(mut self, pragmas: &Pragmas) -> Result<Vec<u8>, Stop> {
        let mut out = Vec::new();
        let mut constants: Vec<_> = pragmas.constants.iter().rev().collect();
        constants.sort_by_key(|constant| constant.register.to_ascii_lowercase());
        for constant in constants {
            let mut line = [b"#pragma def (", constant.target.as_slice(), b", ", &constant.register].concat();
            for &value in &constant.values {
                line.extend_from_slice(b", ");
                line.extend_from_slice(number::general(value).as_bytes());
            }
            line.extend_from_slice(b")\n");
            if line.len() >= LINE_ROOM {
                return Err(Stop::Long);
            }
            out.extend(line);
        }
        for (number, warning) in &pragmas.warnings {
            let level = warning.level.map(|level| match level {
                Level::Disable => "disable",
                Level::Error => "error",
            });
            for kind in warning.once.then_some("once").into_iter().chain(level) {
                out.extend_from_slice(format!("#pragma warning ({kind}:{})\n", number.cast_signed()).as_bytes());
            }
        }
        self.indent();
        out.extend(self.text);
        out.push(0);
        Ok(out)
    }
}
