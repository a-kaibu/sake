//! 作品ごとの互換設定: 対象 (実行ファイルの SHA-256)、回避策の設定、理由、条件、検証結果。
//!
//! 互換層とカーネルは作品を知らない。回避策は [`Options`] の値を変えるだけで、実行の途中で作品の
//! 名前や実行ファイルを見て分岐しない (sake-lint の compat-titles が、製品のコードに作品の名前・
//! 実行ファイルの名前・対象の SHA-256 が現れないことを確かめる)。
//!
//! 形は TOML の一部 (コメント、`[target]`、`[[workaround]]`、`キー = "文字列"`):
//!
//! ```text
//! [target]
//! title = "作品の名前 (人が読むため。照合には使わない)"
//! sha256 = "実行ファイルの SHA-256 (小文字の 16 進 64 桁)"
//!
//! [[workaround]]
//! setting = "speakers"
//! value = "none"
//! reason = "なぜ要るか"
//! condition = "どの使い方で要るか"
//! verified = "何で確かめたか"
//! ```

use sha2::{Digest, Sha256};

use crate::run::{Options, Speakers};

/// 回避策の設定。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting {
    /// ゲストから見える音の出力装置。
    Speakers(Speakers),
}

impl Setting {
    /// 設定の名前 (`setting` の値)。
    ///
    /// # 契約
    /// - 後: 設定の名前 (`setting` の値) @test(profiles_survive_writing_and_reading)
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Setting::Speakers(_) => "speakers",
        }
    }

    /// 設定の値 (`value` の値)。
    ///
    /// # 契約
    /// - 後: 設定の値 (`value` の値) @test(profiles_survive_writing_and_reading)
    #[must_use]
    pub const fn value(self) -> &'static str {
        match self {
            Setting::Speakers(speakers) => speakers.name(),
        }
    }

    /// 名前と値から。知らない名前か値なら `None`。
    ///
    /// # 契約
    /// - 拒む: 知らない名前か値なら `None`
    /// - 後: 名前と値の設定 (`name` と `value` の逆) @test(profiles_survive_writing_and_reading)
    #[must_use]
    pub fn from_names(name: &str, value: &str) -> Option<Setting> {
        match name {
            "speakers" => Speakers::from_name(value).map(Setting::Speakers),
            _unknown => None,
        }
    }

    /// 実行の設定へ当てる。
    ///
    /// # 契約
    /// - 後: 実行の設定のその欄を設定の値にする
    /// - 変える: options.speakers
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    #[flux_rs::spec(fn(Self, &mut Options))]
    const fn apply(self, options: &mut Options) {
        match self {
            Setting::Speakers(speakers) => options.speakers = speakers,
        }
    }
}

/// 一つの回避策。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Workaround {
    /// 設定。
    pub setting: Setting,
    /// なぜ要るか。
    pub reason: String,
    /// どの使い方で要るか。
    pub condition: String,
    /// 何で確かめたか。
    pub verified: String,
}

/// 一つの作品の互換設定。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profile {
    /// 作品の名前 (人が読むため。照合には使わない)。
    pub title: String,
    /// 対象の実行ファイルの SHA-256。
    pub sha256: [u8; 32],
    /// 回避策 (設定の名前ごとに一つまで)。
    pub workarounds: Vec<Workaround>,
}

/// 読めなかった理由と行 (1 から)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CompatError {
    /// 行。
    pub line: usize,
    /// 理由。
    pub reason: &'static str,
}

/// 対象でない実行ファイル。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotTarget;

/// 読んでいる途中の節。
enum Section {
    None,
    Target,
    Workaround,
}

/// 回避策の欄 (読んでいる途中)。
#[derive(Default)]
struct Fields {
    setting: Option<String>,
    value: Option<String>,
    reason: Option<String>,
    condition: Option<String>,
    verified: Option<String>,
    line: usize,
}

/// `"..."` の中身 (`\"` と `\\` だけを戻す)。
///
/// # 契約
/// - 拒む: `"` で囲まれていない、中に裸の `"` がある、または `\"` と `\\` の他の `\` があれば `None`
/// - 後: `"..."` の中身 (`\"` と `\\` を戻す)
fn string(text: &str) -> Option<String> {
    let inner = text.strip_prefix('"')?.strip_suffix('"')?;
    let mut out = String::new();
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next()? {
                escaped @ ('"' | '\\') => out.push(escaped),
                _other => return None,
            },
            '"' => return None,
            other => out.push(other),
        }
    }
    Some(out)
}

/// 文字列を形の `"..."` にする。
///
/// # 契約
/// - 後: `"` と `\` の前に `\` を置いて `"` で囲んだ形 (`string` で戻る)
fn quote(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        if matches!(c, '"' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('"');
    out
}

/// # 契約
/// - 拒む: 小文字の 16 進の 64 文字でなければ `None`
/// - 後: 32 バイトの値
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(&str) -> Option<[u8; 32]>)]
fn hex(text: &str) -> Option<[u8; 32]> {
    let bytes = text.as_bytes();
    if bytes.len() != 64 || !bytes.iter().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(b)) {
        return None;
    }
    let mut out = [0u8; 32];
    for (byte, pair) in out.iter_mut().zip(bytes.as_chunks::<2>().0) {
        *byte = u8::from_str_radix(core::str::from_utf8(pair).ok()?, 16).ok()?;
    }
    Some(out)
}

impl Fields {
    /// # 契約
    /// - 拒む: 欄が足りない、または知らない設定か値なら、その行と理由
    /// - 後: 回避策
    /// - 失敗: 何も変えない
    fn finish(self) -> Result<Workaround, CompatError> {
        let missing = CompatError { line: self.line, reason: "回避策に setting・value・reason・condition・verified の全てが要る" };
        let (Some(setting), Some(value), Some(reason), Some(condition), Some(verified)) = (self.setting, self.value, self.reason, self.condition, self.verified) else {
            return Err(missing);
        };
        let setting = Setting::from_names(&setting, &value).ok_or(CompatError { line: self.line, reason: "知らない設定か値" })?;
        Ok(Workaround { setting, reason, condition, verified })
    }
}

impl Profile {
    /// 互換設定の文書を読む。
    ///
    /// # Errors
    ///
    /// 形が違う、欄が足りない・重なる・空、知らない設定、同じ設定の回避策が二つあれば、その行と理由。
    ///
    /// # 契約
    /// - 拒む: 形が違う、欄が足りない・重なる・空、知らない設定、同じ設定の回避策が二つあれば、その行と理由
    /// - 後: 文書の互換設定 (`render` の逆) @test(profiles_survive_writing_and_reading)
    /// - 失敗: 何も変えない @test(broken_documents_are_refused_with_the_reason)
    pub fn parse(text: &str) -> Result<Profile, CompatError> {
        let mut section = Section::None;
        let mut title = None;
        let mut sha256 = None;
        let mut workarounds: Vec<Workaround> = Vec::new();
        let mut current: Option<Fields> = None;
        let mut last = 0;
        for (at, raw) in text.lines().enumerate() {
            let line = at.saturating_add(1);
            last = line;
            let fail = |reason| CompatError { line, reason };
            let trimmed = raw.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            if trimmed == "[target]" {
                if !matches!(section, Section::None) {
                    return Err(fail("[target] は最初に一つだけ"));
                }
                section = Section::Target;
                continue;
            }
            if trimmed == "[[workaround]]" {
                if matches!(section, Section::None) {
                    return Err(fail("[target] より前の回避策"));
                }
                if let Some(fields) = current.take() {
                    workarounds.push(fields.finish()?);
                }
                current = Some(Fields { line, ..Fields::default() });
                section = Section::Workaround;
                continue;
            }
            let (key, value) = trimmed.split_once('=').ok_or(fail("キー = \"文字列\" の形でない"))?;
            let value = string(value.trim()).ok_or(fail("値が \"文字列\" でない"))?;
            if value.trim().is_empty() {
                return Err(fail("空の値"));
            }
            let slot = match (&section, key.trim(), current.as_mut()) {
                (Section::Target, "title", _) => &mut title,
                (Section::Target, "sha256", _) => &mut sha256,
                (Section::Workaround, "setting", Some(fields)) => &mut fields.setting,
                (Section::Workaround, "value", Some(fields)) => &mut fields.value,
                (Section::Workaround, "reason", Some(fields)) => &mut fields.reason,
                (Section::Workaround, "condition", Some(fields)) => &mut fields.condition,
                (Section::Workaround, "verified", Some(fields)) => &mut fields.verified,
                (Section::None | Section::Target | Section::Workaround, _, _) => return Err(fail("知らないキー")),
            };
            if slot.replace(value).is_some() {
                return Err(fail("同じキーが二つある"));
            }
        }
        if let Some(fields) = current.take() {
            workarounds.push(fields.finish()?);
        }
        let end = CompatError { line: last, reason: "[target] に title と sha256 が要る" };
        let title = title.ok_or(end)?;
        let sha256 = hex(&sha256.ok_or(end)?).ok_or(CompatError { line: last, reason: "sha256 が小文字の 16 進 64 桁でない" })?;
        for (at, workaround) in workarounds.iter().enumerate() {
            if workarounds.iter().skip(at.saturating_add(1)).any(|other| other.setting.name() == workaround.setting.name()) {
                return Err(CompatError { line: last, reason: "同じ設定の回避策が二つある" });
            }
        }
        Ok(Profile { title, sha256, workarounds })
    }

    /// 文書の形にする ([`Profile::parse`] で同じ値に戻る)。
    ///
    /// # 契約
    /// - 後: 文書の形 (`parse` で同じ値に戻る) @test(profiles_survive_writing_and_reading)
    #[must_use]
    pub fn render(&self) -> String {
        let mut out = String::from("[target]\n");
        let sha: String = self.sha256.iter().fold(String::new(), |mut text, byte| { text.push_str(&format!("{byte:02x}")); text });
        out.push_str(&format!("title = {}\nsha256 = {}\n", quote(&self.title), quote(&sha)));
        for workaround in &self.workarounds {
            out.push_str("\n[[workaround]]\n");
            for (key, value) in [
                ("setting", workaround.setting.name()),
                ("value", workaround.setting.value()),
                ("reason", &workaround.reason),
                ("condition", &workaround.condition),
                ("verified", &workaround.verified),
            ] {
                out.push_str(&format!("{key} = {}\n", quote(value)));
            }
        }
        out
    }

    /// 実行ファイル `exe` に当てた実行の設定。対象でなければ当てない。
    ///
    /// # Errors
    ///
    /// `exe` の SHA-256 が対象と違えば [`NotTarget`]。
    ///
    /// # 契約
    /// - 拒む: `exe` の SHA-256 が対象と違えば `NotTarget`
    /// - 後: 回避策を順に当てた実行の設定 @test(an_applied_profile_runs_like_the_setting_itself)
    /// - 失敗: 何も変えない @test(other_executables_are_not_targets)
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
    #[flux_rs::spec(fn(&Self, &[u8], Options) -> Result<Options, NotTarget>)]
    pub fn apply(&self, exe: &[u8], options: Options) -> Result<Options, NotTarget> {
        if Sha256::digest(exe).as_slice() != self.sha256 {
            return Err(NotTarget);
        }
        let mut options = options;
        for workaround in &self.workarounds {
            workaround.setting.apply(&mut options);
        }
        Ok(options)
    }
}
