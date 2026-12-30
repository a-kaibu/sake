//! SMT-LIB の S 式の読み方。

/// S 式。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Node {
    Atom(String),
    List(Vec<Node>),
}

impl Node {
    pub fn atom(&self) -> Option<&str> {
        if let Self::Atom(atom) = self { Some(atom) } else { None }
    }

    pub fn list(&self) -> &[Self] {
        if let Self::List(items) = self { items } else { &[] }
    }

    /// `|` で囲む名前なら、中の名前。
    pub fn name(&self) -> Option<&str> {
        self.atom().map(|atom| atom.trim_matches('|'))
    }

    /// `(_ 名前 数...)` の形の、名前と数。
    pub(super) fn indexed(&self) -> Option<(&str, Vec<u32>)> {
        let [mark, name, numbers @ ..] = self.list() else { return None };
        let numbers = numbers.iter().map(|number| number.atom()?.parse().ok()).collect::<Option<Vec<u32>>>()?;
        (mark.atom() == Some("_")).then_some((name.atom()?, numbers))
    }

    /// 型 `(_ BitVec 幅)` の幅。
    pub fn width(&self) -> Option<u32> {
        match self.indexed()? {
            ("BitVec", numbers) => numbers.first().copied(),
            _ => None,
        }
    }
}

/// 次の字句と、その後の文。
fn token(text: &str) -> Option<(&str, &str)> {
    let text = text.trim_start();
    let first = text.chars().next()?;
    let end = match first {
        '(' | ')' => 1,
        '"' | '|' => text[1..].find(first)? + 2,
        _ => text.find(|c: char| c.is_whitespace() || "()|\"".contains(c)).unwrap_or(text.len()),
    };
    Some(text.split_at(end))
}

/// `text` の S 式の並び (行の終わりの ` ; ` からの注を除く)。
pub fn parse(text: &str) -> Result<Vec<Node>, String> {
    let text: Vec<&str> = text.lines().map(|line| line.split(" ; ").next().unwrap_or(line)).collect();
    let text = text.join("\n");
    let (mut rest, mut open) = (text.as_str(), vec![Vec::new()]);
    while let Some((token, after)) = token(rest) {
        rest = after;
        let done = match token {
            "(" => {
                open.push(Vec::new());
                continue;
            }
            ")" => Node::List(open.pop().ok_or("括弧が合わない")?),
            atom => Node::Atom(atom.to_owned()),
        };
        open.last_mut().ok_or("括弧が合わない")?.push(done);
    }
    match <[_; 1]>::try_from(open) {
        Ok([nodes]) if rest.trim().is_empty() => Ok(nodes),
        _ => Err("括弧が合わない".to_owned()),
    }
}
