//! crate sake の単体試験の `#[test]`。
//!
//! rustc の `#[test]` は、試験の実行ファイルとして作るとき (`--test`) だけ関数を残す。こちらは関数をそのまま残し、ライブラリの中の一覧
//! (`sake::unit::UNITS`) に足すので、試験のために crate をもう一度コンパイルしない。

use proc_macro::{Delimiter, Group, Ident, Literal, Punct, Spacing, Span, TokenStream, TokenTree};
// 使わないが、feature をそろえるために依存する (Cargo.toml)。
use syn3 as _;

/// 関数の宣言の名前。
fn name(item: &TokenStream) -> Option<Ident> {
    let mut tokens = item.clone().into_iter();
    tokens.by_ref().find(|token| matches!(token, TokenTree::Ident(word) if word.to_string() == "fn"))?;
    match tokens.next()? {
        TokenTree::Ident(name) => Some(name),
        TokenTree::Group(_) | TokenTree::Punct(_) | TokenTree::Literal(_) => None,
    }
}

/// `compile_error!("理由");`
fn refused(reason: &str) -> TokenStream {
    let reason = TokenTree::Group(Group::new(Delimiter::Parenthesis, TokenTree::Literal(Literal::string(reason)).into()));
    let bang = TokenTree::Punct(Punct::new('!', Spacing::Alone));
    [TokenTree::Ident(Ident::new("compile_error", Span::call_site())), bang, reason, TokenTree::Punct(Punct::new(';', Spacing::Alone))].into_iter().collect()
}

/// 関数を残し、`crate::unit::UNITS` に足す。関数の値は、`main` と同じく [`std::process::Termination`] が通ったかを決める。
#[proc_macro_attribute]
pub fn test(_: TokenStream, item: TokenStream) -> TokenStream {
    let Some(name) = name(&item) else { return refused("#[test] は関数に付ける") };
    let listed = format!(
        "const _: () = {{
            #[::linkme::distributed_slice(crate::unit::UNITS)]
            static LISTED: crate::unit::Unit = crate::unit::Unit {{
                module: ::core::module_path!(),
                name: \"{name}\",
                run: || ::std::process::Termination::report({name}()) == ::std::process::ExitCode::SUCCESS,
            }};
        }};"
    );
    match listed.parse::<TokenStream>() {
        Ok(listed) => item.into_iter().chain(listed).collect(),
        Err(_) => refused("一覧に足す字句を作れない"),
    }
}
