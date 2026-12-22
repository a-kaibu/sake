//! `#pragma` の指令と、出力の前に溜めておくもの。

use std::collections::BTreeMap;

use super::expand::Expander;
use super::number;
use super::scan;
use super::state::{State, Stop};
use super::token::{Kind, Token};

/// 行列の並べ方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Major {
    /// 行ごと。
    Row,
    /// 列ごと。
    Column,
}

/// 警告の扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Level {
    /// 出さない。
    Disable,
    /// 誤りにする。
    Error,
}

/// 1 つの番号の警告の設定。
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Warning {
    /// 1 度だけ出すか。
    pub(super) once: bool,
    /// 扱い。
    pub(super) level: Option<Level>,
}

/// `#pragma def` の定数。
#[derive(Clone, Debug)]
pub(super) struct Constant {
    /// 1 つ目の名前。
    pub(super) target: Vec<u8>,
    /// 2 つ目の名前 (レジスター)。
    pub(super) register: Vec<u8>,
    /// 値。
    pub(super) values: Vec<f64>,
}

/// 溜まったもの。
#[derive(Debug, Default)]
pub(super) struct Pragmas {
    /// 定数。
    pub(super) constants: Vec<Constant>,
    /// 番号ごとの警告の設定。
    pub(super) warnings: BTreeMap<u32, Warning>,
    /// 次の字句の前に書く、行列の並べ方。
    pub(super) major: Option<Major>,
    /// 次の字句の前に書く、止める規則の名前。
    pub(super) rule: Option<Vec<u8>>,
}

/// 警告の設定の種類。
#[derive(Clone, Copy, Debug)]
enum Change {
    /// 1 度だけ出す。
    Once,
    /// 扱いを決める。番号の段なら扱いだけを消す。
    Level(Option<Level>),
    /// 元に戻す。
    Default,
}

/// 指令の終わり方。
#[derive(Clone, Copy, Debug)]
enum End {
    /// 行の終わりを読んだ。
    Line(Token),
    /// 合わない字句を読んだ。その位置に行の終わりを 1 つ足す。
    Broken(Token),
}

/// 字句 `token` で終わる終わり方。
///
/// # 契約
/// - 後: 行の終わりなら [`End::Line`]、他は [`End::Broken`]
///
/// 篩型で絞らない: 字句はどの値でも
#[flux_rs::spec(fn(Token) -> End)]
const fn end(token: Token) -> End {
    if token.ends() { End::Line(token) } else { End::Broken(token) }
}

/// `#pragma` の後ろを読んで済ませる。
///
/// # 契約
/// - 拒む: 展開が続けられなければ [`Stop`]
/// - 後: 知らない名前は警告にする。合わない所から行の終わりまでは読み飛ばす @test(sake::guests d3dpreprag::the_default_host_matches_windows)
/// - 変える: state
/// - 失敗: 変えうる state — 指令の途中で止まる
///
/// 篩型で絞らない: 引数が無い
#[flux_rs::spec(fn(&mut State) -> Result<(), Stop>)]
pub(super) fn read(state: &mut State) -> Result<(), Stop> {
    let word = state.plain();
    let done = if word.kind == Kind::Word {
        match state.sources.bytes(word.text) {
            b"message" => message(state)?,
            b"ruledisable" => rule(state).unwrap_or_else(end),
            b"pack_matrix" => matrix(state).unwrap_or_else(end),
            b"warning" => warning(state).unwrap_or_else(end),
            b"def" => constant(state).unwrap_or_else(End::Broken),
            other => {
                let name = other.to_vec();
                state.report(word.place, "warning X3568", &[b"'", &name, b"' : unknown pragma ignored"]);
                End::Broken(word)
            }
        }
    } else {
        end(word)
    };
    let (End::Line(token) | End::Broken(token)) = done;
    state.queue.push_back(token.newline());
    if matches!(done, End::Broken(_)) && !token.ends() {
        state.drop_line();
    }
    Ok(())
}

/// 次の字句が記号 `mark` であること。
///
/// # 契約
/// - 拒む: 違えばその字句
/// - 後: 記号を読んだ
/// - 変える: state
/// - 失敗: 変えうる state — 違う字句も読む
///
/// 篩型で絞らない: 記号はどれでも
#[flux_rs::spec(fn(&mut State, &[u8]) -> Result<(), Token>)]
fn mark(state: &mut State, mark: &[u8]) -> Result<(), Token> {
    let token = state.plain();
    if state.sources.is(&token, mark) { Ok(()) } else { Err(token) }
}

/// 文字列の字句 `token` の中身。
///
/// # 契約
/// - 後: 引用符を除き、逆斜線を解いて、NUL の前で切る @test(sake::guests d3dpreprag::the_default_host_matches_windows)
///
/// 篩型で絞らない: 字句は文字列
#[flux_rs::spec(fn(&State, &Token) -> Vec<u8>)]
fn text(state: &State, token: &Token) -> Vec<u8> {
    let bytes = state.sources.bytes(token.text);
    let mut text = scan::unescape(bytes.get(1..bytes.len().saturating_sub(1)).unwrap_or_default());
    if let Some(end) = text.iter().position(|&byte| byte == 0) {
        text.truncate(end);
    }
    text
}

/// `#pragma message`。
///
/// # 契約
/// - 拒む: 展開が続けられなければ [`Stop`]
/// - 後: 並んだ文字列をつなげて、誤りの文に足す。引数はマクロを展開する。`__FILE__` は文字列でも名前でもなく、文字列の並びを終える @test(sake::guests d3dpreprag::the_default_host_matches_windows)
/// - 変える: state
/// - 失敗: 変えうる state — 途中で止まった展開は続けない
///
/// 篩型で絞らない: 引数が無い
#[flux_rs::spec(fn(&mut State) -> Result<End, Stop>)]
fn message(state: &mut State) -> Result<End, Stop> {
    if let Err(token) = mark(state, b"(") {
        return Ok(end(token));
    }
    let mut expander = Expander::default();
    let mut token = expander.next(state)?.token;
    if token.kind == Kind::Newline {
        return Ok(End::Broken(expander.next(state)?.token));
    }
    let mut line: Option<Vec<u8>> = None;
    while token.kind == Kind::String {
        line.get_or_insert_default().extend(text(state, &token));
        token = expander.next(state)?.token;
    }
    if token.ends() || (token.kind == Kind::Word && !state.sources.bytes(token.text).starts_with(b"\"")) {
        return Ok(end(token));
    }
    if let Some(line) = line {
        state.errors.extend(line);
        state.errors.push(b'\n');
    }
    let before = core::mem::replace(&mut state.aside, Some(state.calling.len()));
    let last = expander.next(state);
    state.aside = before;
    Ok(end(last?.token))
}

/// `#pragma ruledisable`。
///
/// # 契約
/// - 拒む: 文字列か符号の無い整数でなければ、その字句
/// - 後: 規則の名前を溜める。整数なら `(null)` @test(sake::guests d3dpreprag::the_default_host_matches_windows)
/// - 変える: state
/// - 失敗: 変えうる state — 違う字句も読む
///
/// 篩型で絞らない: 引数が無い
#[flux_rs::spec(fn(&mut State) -> Result<End, Token>)]
fn rule(state: &mut State) -> Result<End, Token> {
    let token = state.plain();
    state.pragmas.rule = Some(match token.kind {
        Kind::String => text(state, &token),
        Kind::Integer if scan::value(state.sources.bytes(token.text)).unsigned => b"(null)".to_vec(),
        Kind::Integer | Kind::Word | Kind::Float | Kind::Quote | Kind::Mark | Kind::Newline | Kind::End => return Err(token),
    });
    Ok(end(state.plain()))
}

/// `#pragma pack_matrix`。
///
/// # 契約
/// - 拒む: 形が違えば、合わない字句
/// - 後: `(row_major)` か `(column_major)` だけが並べ方を溜める @test(sake::guests d3dpreprag::the_default_host_matches_windows)
/// - 変える: state
/// - 失敗: 変えうる state — 違う字句も読む
///
/// 篩型で絞らない: 引数が無い
#[flux_rs::spec(fn(&mut State) -> Result<End, Token>)]
fn matrix(state: &mut State) -> Result<End, Token> {
    mark(state, b"(")?;
    let name = state.plain();
    if state.sources.is(&name, b")") {
        return Ok(end(state.plain()));
    }
    if name.kind != Kind::Word {
        return Err(name);
    }
    mark(state, b")")?;
    let done = state.plain();
    if done.ends() {
        match state.sources.bytes(name.text) {
            b"row_major" => state.pragmas.major = Some(Major::Row),
            b"column_major" => state.pragmas.major = Some(Major::Column),
            _ => {}
        }
    }
    Ok(end(done))
}

/// `#pragma warning`。
///
/// # 契約
/// - 拒む: 形が違えば、合わない字句
/// - 後: 全体が正しいときだけ設定を変える @test(sake::guests d3dpreprag::the_default_host_matches_windows)
/// - 変える: state
/// - 失敗: 変えうる state — 違う字句も読む
///
/// 篩型で絞らない: 引数が無い
#[flux_rs::spec(fn(&mut State) -> Result<End, Token>)]
fn warning(state: &mut State) -> Result<End, Token> {
    mark(state, b"(")?;
    let mut changes: Vec<(Change, u32)> = Vec::new();
    let mut token = state.plain();
    let mut more = !state.sources.is(&token, b")");
    while more {
        let change = change(state, &token).ok_or(token)?;
        mark(state, b":")?;
        token = state.plain();
        if token.kind != Kind::Integer {
            return Err(token);
        }
        while token.kind == Kind::Integer {
            let number = u32::try_from(scan::value(state.sources.bytes(token.text)).value).map_err(|_| token)?;
            changes.push((change, number));
            token = state.plain();
        }
        more = state.sources.is(&token, b";");
        if more {
            token = state.plain();
        } else if !state.sources.is(&token, b")") {
            return Err(token);
        }
    }
    let done = state.plain();
    if done.ends() {
        for (change, number) in changes {
            let warning = state.pragmas.warnings.entry(number).or_default();
            match change {
                Change::Once => warning.once = true,
                Change::Level(level) => warning.level = level,
                Change::Default => *warning = Warning::default(),
            }
        }
    }
    Ok(end(done))
}

/// 警告の設定の種類の字句 `token`。
///
/// # 契約
/// - 拒む: 知らない名前か、1〜4 でない数なら `None`
/// - 後: 名前か段の種類 @test(sake::guests d3dpreprag::the_default_host_matches_windows)
///
/// 篩型で絞らない: 字句はどの値でも
#[flux_rs::spec(fn(&State, &Token) -> Option<Change>)]
fn change(state: &State, token: &Token) -> Option<Change> {
    let bytes = state.sources.bytes(token.text);
    match (token.kind, bytes) {
        (Kind::Word, b"disable") => Some(Change::Level(Some(Level::Disable))),
        (Kind::Word, b"error") => Some(Change::Level(Some(Level::Error))),
        (Kind::Word, b"once") => Some(Change::Once),
        (Kind::Word, b"default") => Some(Change::Default),
        (Kind::Integer, _) => (!scan::quoted(bytes) && (1..=4).contains(&scan::value(bytes).value)).then_some(Change::Level(None)),
        _ => None,
    }
}

/// `#pragma def`。
///
/// # 契約
/// - 拒む: 形が違えば、合わない字句
/// - 後: 全体が正しいときだけ定数を溜める @test(sake::guests d3dpreprag::the_default_host_matches_windows)
/// - 変える: state
/// - 失敗: 変えうる state — 違う字句も読む
///
/// 篩型で絞らない: 引数が無い
#[flux_rs::spec(fn(&mut State) -> Result<End, Token>)]
fn constant(state: &mut State) -> Result<End, Token> {
    mark(state, b"(")?;
    let target = word(state)?;
    mark(state, b",")?;
    let register = word(state)?;
    let mut values = Vec::new();
    for _ in 0..4u8 {
        mark(state, b",")?;
        values.push(value(state)?);
    }
    mark(state, b")")?;
    let done = state.plain();
    if done.ends() {
        state.pragmas.constants.push(Constant { target, register, values });
    }
    Ok(end(done))
}

/// 次の字句の名前。
///
/// # 契約
/// - 拒む: 名前でなければその字句
/// - 後: 名前の文字
/// - 変える: state
/// - 失敗: 変えうる state — 違う字句も読む
///
/// 篩型で絞らない: 引数が無い
#[flux_rs::spec(fn(&mut State) -> Result<Vec<u8>, Token>)]
fn word(state: &mut State) -> Result<Vec<u8>, Token> {
    let token = state.plain();
    if token.kind == Kind::Word { Ok(state.sources.bytes(token.text).to_vec()) } else { Err(token) }
}

/// 次の数。前に `-` があれば符号を反す。
///
/// # 契約
/// - 拒む: 数でなければその字句
/// - 後: 倍精度の値 @test(sake::guests d3dpreprag::the_default_host_matches_windows)
/// - 変える: state
/// - 失敗: 変えうる state — 違う字句も読む
///
/// 篩型で絞らない: 引数が無い
#[flux_rs::spec(fn(&mut State) -> Result<f64, Token>)]
fn value(state: &mut State) -> Result<f64, Token> {
    let mut token = state.plain();
    let minus = state.sources.is(&token, b"-");
    if minus {
        token = state.plain();
    }
    let bytes = state.sources.bytes(token.text);
    let value = match token.kind {
        Kind::Integer => number::real(&scan::value(bytes)),
        Kind::Float => number::parse(bytes).0,
        Kind::Word | Kind::String | Kind::Quote | Kind::Mark | Kind::Newline | Kind::End => return Err(token),
    };
    Ok(if minus { -value } else { value })
}
