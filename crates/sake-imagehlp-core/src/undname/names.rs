//! 名前と修飾 (名前空間、クラス)。

use sake_num::{Absent, OrAbsent as _};

use super::OUT_MAX;
use super::cursor::Reader;
use super::tables;

/// 記号の自分の名前。符号化が要る形に分ける。
pub(super) enum Own {
    Name(Vec<u8>),
    /// 構築子・破棄子・変換は、テンプレートの引数 (`<...>` か空) を持つ。
    Constructor(Vec<u8>),
    Destructor(Vec<u8>),
    Conversion(Vec<u8>),
}

/// 修飾 (内側が先) を付けた名前。
pub(super) fn qualified(own: &Own, scopes: &[Vec<u8>]) -> Vec<u8> {
    let class = scopes.first().map(Vec::as_slice).absent_default(Absent::Empty);
    let last = match own {
        Own::Name(name) => name.clone(),
        Own::Constructor(arguments) => [class, arguments].concat(),
        Own::Destructor(arguments) => [b"~".as_slice(), class, arguments].concat(),
        Own::Conversion(arguments) => [b"operator".as_slice(), arguments].concat(),
    };
    let mut out = Vec::new();
    for scope in scopes.iter().rev() {
        out.extend_from_slice(scope);
        out.extend_from_slice(b"::");
    }
    out.extend_from_slice(&last);
    out
}

impl Reader<'_> {
    /// 自分の名前と、その修飾。
    pub(super) fn full_name(&mut self, type_name: bool) -> Option<(Own, Vec<Vec<u8>>)> {
        let own = self.unqualified(type_name)?;
        let scopes = self.scopes()?;
        Some((own, scopes))
    }

    /// クラスの型を名指す名前 (`Name@Outer@@`)。
    pub(super) fn type_name(&mut self) -> Option<Vec<u8>> {
        let (own, scopes) = self.full_name(true)?;
        Some(qualified(&own, &scopes))
    }

    /// 修飾の無い自分の名前。
    pub(super) fn unqualified(&mut self, type_name: bool) -> Option<Own> {
        if self.eat_str(b"?$") {
            // テンプレート: 関数の (`??$name@`, `??$?0`) か、単独の名前
            if self.eat(b'?') {
                let special = self.special()?;
                let arguments = self.template_arguments(None)?;
                return Some(match special {
                    Own::Name(name) => Own::Name([name, arguments].concat()),
                    Own::Constructor(_) => Own::Constructor(arguments),
                    Own::Destructor(_) => Own::Destructor(arguments),
                    Own::Conversion(_) => Own::Conversion(arguments),
                });
            }
            let full = self.template_name()?;
            // 型の名前は全体を覚える。記号の自分のテンプレートの名前は覚えない
            if type_name {
                self.remember(&full);
            }
            return Some(Own::Name(full));
        }
        if self.eat(b'?') {
            return self.special();
        }
        if let Some(digit) = self.peek().filter(u8::is_ascii_digit) {
            self.skip(1);
            return Some(Own::Name(self.recall(digit)?));
        }
        let name = self.identifier()?;
        self.remember(&name);
        Some(Own::Name(name))
    }

    /// `?$` の後の `名前@引数@`。
    pub(super) fn template_name(&mut self) -> Option<Vec<u8>> {
        let name = self.identifier()?;
        let arguments = self.template_arguments(Some(&name))?;
        (name.len().saturating_add(arguments.len()) <= OUT_MAX).then(|| [name, arguments].concat())
    }

    /// `??` の後: 構築子・破棄子・演算子・コンパイラの作る名前。
    fn special(&mut self) -> Option<Own> {
        let code = self.next()?;
        Some(match code {
            b'0' => Own::Constructor(Vec::new()),
            b'1' => Own::Destructor(Vec::new()),
            b'B' => Own::Conversion(Vec::new()),
            b'_' if self.eat(b'_') => self.doubly_extended()?,
            b'_' if self.eat(b'R') => self.rtti()?,
            b'_' => Own::Name(tables::extended(self.next()?)?.into()),
            _ => Own::Name(tables::operator(code)?.into()),
        })
    }

    /// `??__X`: 動的な初期化子、利用者定義の字面、他。
    fn doubly_extended(&mut self) -> Option<Own> {
        let code = self.next()?;
        Some(match code {
            b'E' | b'F' => {
                let what = if code == b'E' { "dynamic initializer" } else { "dynamic atexit destructor" };
                let name = if self.peek() == Some(b'?') {
                    let name = self.nested_name()?;
                    self.expect(b'@')?;
                    name
                } else {
                    self.identifier()?
                };
                Own::Name([b"`".as_slice(), what.as_bytes(), b" for '", &name, b"''"].concat())
            }
            b'K' => Own::Name([b"operator \"\" ".as_slice(), &self.identifier()?].concat()),
            _ => Own::Name(tables::doubly_extended(code)?.into()),
        })
    }

    /// `??_R`: RTTI の名前 (型の記述は [`Reader::symbol`] が読む)。
    fn rtti(&mut self) -> Option<Own> {
        let code = self.next()?;
        Some(Own::Name(match code {
            b'1' => {
                let first = self.signed()?;
                let second = self.signed()?;
                let third = self.signed()?;
                let fourth = self.signed()?;
                [b"`RTTI Base Class Descriptor at (".as_slice(), &first, b",", &second, b",", &third, b",", &fourth, b")'"].concat()
            }
            b'2' => b"`RTTI Base Class Array'".to_vec(),
            b'3' => b"`RTTI Class Hierarchy Descriptor'".to_vec(),
            b'4' => b"`RTTI Complete Object Locator'".to_vec(),
            _ => return None,
        }))
    }

    /// `@` までの修飾。名前空間、クラス、無名の名前空間、関数の中の `` `function'::`N' ``。
    pub(super) fn scopes(&mut self) -> Option<Vec<Vec<u8>>> {
        let mut scopes = Vec::new();
        let mut total = 0_usize;
        loop {
            match self.peek()? {
                b'@' => {
                    self.skip(1);
                    return Some(scopes);
                }
                digit if digit.is_ascii_digit() => {
                    self.skip(1);
                    scopes.push(self.recall(digit)?);
                }
                b'?' => {
                    self.skip(1);
                    self.question_scope(&mut scopes)?;
                }
                _ => {
                    let name = self.identifier()?;
                    self.remember(&name);
                    scopes.push(name);
                }
            }
            total = total.saturating_add(scopes.last().map(Vec::len).absent(Absent::Empty, 0));
            if total > OUT_MAX {
                return None;
            }
        }
    }

    /// `?` で始まる修飾。
    fn question_scope(&mut self, scopes: &mut Vec<Vec<u8>>) -> Option<()> {
        match self.peek()? {
            b'$' => {
                self.skip(1);
                let full = self.template_name()?;
                self.remember(&full);
                scopes.push(full);
            }
            b'A' => {
                self.skip(1);
                self.identifier()?;
                let name = b"`anonymous namespace'".to_vec();
                self.remember(&name);
                scopes.push(name);
            }
            // 記号の全体
            b'?' => {
                let symbol = self.inner_symbol()?;
                scopes.push(quoted(&symbol));
            }
            _ => {
                let number = self.signed()?;
                scopes.push(quoted(&number));
                if self.eat(b'?') {
                    let symbol = self.inner_symbol()?;
                    scopes.push(quoted(&symbol));
                }
            }
        }
        Some(())
    }

    /// 名前の中の修飾名 (外の表を使い回す)。
    fn inner_symbol(&mut self) -> Option<Vec<u8>> {
        self.deeper(32, Self::symbol)
    }
}

/// `` `text' ``。
fn quoted(text: &[u8]) -> Vec<u8> {
    [b"`".as_slice(), text, b"'"].concat()
}
