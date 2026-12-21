//! build スクリプトが `OUT_DIR` に書く表の Rust の字句を組み立てる道具。String への書き込みは失敗しないので、
//! 誤りを返さない形で書く。

/// 作るソースへ字句を足す (String への書き込みは失敗しないので、誤りを返さない)。
pub trait Lines {
    /// `text` を足す。
    fn put(&mut self, text: std::fmt::Arguments<'_>);
    /// `text` と改行を足す。
    fn line(&mut self, text: std::fmt::Arguments<'_>);
    /// doc `doc` の行と、その項目 `code` の行を足す。
    fn item(&mut self, doc: &str, code: std::fmt::Arguments<'_>) {
        self.line(format_args!("/// {doc}"));
        self.line(code);
    }
}

impl Lines for String {
    fn put(&mut self, text: std::fmt::Arguments<'_>) {
        self.push_str(&std::fmt::format(text));
    }

    fn line(&mut self, text: std::fmt::Arguments<'_>) {
        self.put(text);
        self.push('\n');
    }
}

/// doc `doc` の付いた表 `head: [ty; N]` (`head` は `const NAME` など) の Rust。要素の字句は `items`。
#[must_use]
pub fn table(doc: &str, head: &str, ty: &str, items: &[String]) -> String {
    format!("/// {doc}\n{head}: [{ty}; {}] = [{}];\n", items.len(), items.join(", "))
}

/// doc `doc` の付いた表 `head: [ty; N]` の Rust。要素は `items` を Debug で書く。
#[must_use]
pub fn debug_table<T: std::fmt::Debug>(doc: &str, head: &str, ty: &str, items: &[T]) -> String {
    let listed: Vec<String> = items.iter().map(|item| format!("{item:?}")).collect();
    table(doc, head, ty, &listed)
}

/// doc `doc` の付いた `pub const name: [u32; N]` の表 (値は 8 桁の 16 進) の Rust。
#[must_use]
pub fn u32_table(doc: &str, name: &str, entries: &[u32]) -> String {
    let listed: Vec<String> = entries.iter().map(|entry| format!("{entry:#010x}")).collect();
    table(doc, &format!("pub const {name}"), "u32", &listed)
}
