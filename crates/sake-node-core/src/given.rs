//! 記録・再生・縮小で、実行するものに添える指定。JavaScript (node/trace.mjs) が語を 0 で区切って引数の領域に書く。
//!
//! 語は順に、実行ファイルの名前、書体の一覧 (`supplied`・`measured`)、標準入力 (`nul`・`pipe`)、画面の大きさ、
//! ポップアップメニュー (`unsupported`・`undrawn`)、OpenGL (`generic`・`driver`)、互換設定の中身、
//! 残す出力、その後がゲストの引数の一つずつ。画面の大きさ・互換設定・残す出力は、無ければ空の語、あれば `=` に続ける。

/// 引数の領域の語。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Given<'a> {
    /// 実行ファイルの名前。
    pub name: &'a str,
    /// 書体の一覧の選び方。
    pub font_list: &'a str,
    /// 標準入力の渡し方。
    pub stdin: &'a str,
    /// ポップアップメニューの開き方。
    pub popup_menus: &'a str,
    /// ゲストから見える OpenGL。
    pub opengl: &'a str,
    /// 画面の大きさ。
    pub screen: Option<&'a str>,
    /// 互換設定の中身。
    pub compat: Option<&'a str>,
    /// 縮めた記録が出力に含み続ける文字列。
    pub keep: Option<&'a str>,
    /// ゲストの引数。
    pub arguments: Vec<&'a str>,
}

/// 無いかもしれない語: 空なら無く、`=` で始まればその後ろ。他は使えない語。
fn optional(word: &str) -> Result<Option<&str>, &str> {
    if word.is_empty() { Ok(None) } else { word.strip_prefix('=').map(Some).ok_or(word) }
}

impl<'a> Given<'a> {
    /// 引数の領域 `bytes` の語。
    ///
    /// # 契約
    /// - 拒む: UTF-8 でないか、語が八つに足りないか、無いかもしれない語が空でも `=` 始まりでもなければ `None`
    /// - 後: 0 で区切った語を順に欄へ置き、残りの語を引数にしたもの @test(the_words_written_by_javascript_come_back)
    #[must_use]
    pub fn read(bytes: &'a [u8]) -> Option<Given<'a>> {
        let mut words = core::str::from_utf8(bytes).ok()?.split('\0');
        let name = words.next()?;
        let font_list = words.next()?;
        let stdin = words.next()?;
        let screen = optional(words.next()?).ok()?;
        let popup_menus = words.next()?;
        let opengl = words.next()?;
        let compat = optional(words.next()?).ok()?;
        let keep = optional(words.next()?).ok()?;
        Some(Given { name, font_list, stdin, popup_menus, opengl, screen, compat, keep, arguments: words.collect() })
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    /// 0 を含まない語。
    fn word() -> impl Strategy<Value = String> {
        "[^\0]{0,12}"
    }

    proptest! {
        #[test]
        fn the_words_written_by_javascript_come_back(
            fixed in [word(), word(), word(), word(), word()],
            screen in proptest::option::of(word()),
            compat in proptest::option::of(word()),
            keep in proptest::option::of(word()),
            arguments in proptest::collection::vec(word(), 0..5),
        ) {
            // node/trace.mjs と同じ書き方で組む。
            let marked = |value: &Option<String>| value.as_ref().map_or_else(String::new, |value| format!("={value}"));
            let [name, font_list, stdin, popup_menus, opengl] = &fixed;
            let mut words = vec![name.clone(), font_list.clone(), stdin.clone(), marked(&screen), popup_menus.clone(), opengl.clone(), marked(&compat), marked(&keep)];
            words.extend(arguments.iter().cloned());
            let text = words.join("\0");
            let read = Given::read(text.as_bytes()).unwrap();
            prop_assert_eq!([read.name, read.font_list, read.stdin, read.popup_menus, read.opengl], [name.as_str(), font_list, stdin, popup_menus, opengl]);
            prop_assert_eq!(read.screen, screen.as_deref());
            prop_assert_eq!(read.compat, compat.as_deref());
            prop_assert_eq!(read.keep, keep.as_deref());
            prop_assert_eq!(read.arguments, arguments);
        }

        #[test]
        fn fewer_than_eight_words_are_refused(words in proptest::collection::vec("[a-z]{0,4}", 0..8)) {
            let text = words.join("\0");
            prop_assert_eq!(Given::read(text.as_bytes()), None);
        }
    }
}
