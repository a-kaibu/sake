//! #pragma warning の読み方。

use super::*;

/// `#pragma message`。
///
/// # 契約
/// - 拒む: 展開が続けられなければ [`Stop`]
/// - 後: 並んだ文字列をつなげて、誤りの文に足す。引数はマクロを展開する。`__FILE__` は文字列でも名前でもなく、文字列の並びを終える @test(sake::guests d3dpreprag::the_default_host_matches_windows)
/// - 失敗: 変えうる state — 途中で止まった展開は続けない
#[flux_rs::spec(fn(&mut State) -> Result<End, Stop>)]
pub(super) fn message(state: &mut State) -> Result<End, Stop> {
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
    let before = state.aside.replace(state.calling.len());
    let last = expander.next(state);
    state.aside = before;
    Ok(end(last?.token))
}

/// `#pragma ruledisable`。
///
/// # 契約
/// - 拒む: 文字列か符号の無い整数でなければ、その字句
/// - 後: 規則の名前を溜める。整数なら `(null)` @test(sake::guests d3dpreprag::the_default_host_matches_windows)
/// - 失敗: 変えうる state — 違う字句も読む
#[flux_rs::spec(fn(&mut State) -> Result<End, Token>)]
pub(super) fn rule(state: &mut State) -> Result<End, Token> {
    let token = state.plain();
    state.pragmas.rule = Some(match token.kind {
        Kind::String => text(state, &token),
        Kind::Integer if scan::value(state.sources.bytes(token.text)).unsigned => b"(null)".to_vec(),
        Kind::Integer | Kind::Word | Kind::Float | Kind::Quote | Kind::Mark | Kind::Newline | Kind::End => return Err(token),
    });
    Ok(end(state.plain()))
}

/// `#pragma warning`。
///
/// # 契約
/// - 拒む: 形が違えば、合わない字句
/// - 後: 全体が正しいときだけ設定を変える @test(sake::guests d3dpreprag::the_default_host_matches_windows)
/// - 失敗: 変えうる state — 違う字句も読む
#[flux_rs::spec(fn(&mut State) -> Result<End, Token>)]
pub(super) fn warning(state: &mut State) -> Result<End, Token> {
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
