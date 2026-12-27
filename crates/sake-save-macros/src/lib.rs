//! `#[derive(Save)]`: 欄と種類の並びの順から、`sake_save::Save` の書き方と読み方を作る。使い方は `sake_save` の説明にある。

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::parse::{Parse, ParseStream};
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::{Attribute, Data, DeriveInput, Error, Expr, Fields, Ident, Result, Token, Type, parse_macro_input, parse_quote};

/// `#[save(..)]` の中の一つ。
enum Item {
    /// 書かない欄に、読み込みのときに入れる値。
    Skip(Expr),
    /// 代わりに書く型。型の約束は、この型からの `TryFrom` が確かめる。
    Through(Type),
    /// 読んだ値が型の約束を守るかを確かめる関数 (`fn(&Self) -> bool`)。
    Valid(Expr),
}

impl Parse for Item {
    fn parse(input: ParseStream<'_>) -> Result<Item> {
        let name: Ident = input.parse()?;
        input.parse::<Token![=]>()?;
        match name.to_string().as_str() {
            "skip" => Ok(Item::Skip(input.parse()?)),
            "through" => Ok(Item::Through(input.parse()?)),
            "valid" => Ok(Item::Valid(input.parse()?)),
            _ => Err(Error::new(name.span(), "skip・through・valid のどれかを書く")),
        }
    }
}

/// 全ての `#[save(..)]` の中身。
fn items(attrs: &[Attribute]) -> Result<Vec<Item>> {
    let mut found = Vec::new();
    for attr in attrs.iter().filter(|attr| attr.path().is_ident("save")) {
        found.extend(attr.parse_args_with(Punctuated::<Item, Token![,]>::parse_terminated)?);
    }
    Ok(found)
}

/// 書かない欄に入れる値。書く欄なら `None`。
fn skipped(field: &syn::Field) -> Result<Option<Expr>> {
    let mut items = items(&field.attrs)?.into_iter();
    match (items.next(), items.next()) {
        (None, _) => Ok(None),
        (Some(Item::Skip(value)), None) => Ok(Some(value)),
        (Some(_), _) => Err(Error::new(field.span(), "欄に付けるのは skip 一つだけ (through と valid は型に付ける)")),
    }
}

/// 型の `save` と `load` の中身。
struct Methods {
    save: TokenStream,
    load: TokenStream,
}

/// 欄の集まり一つ (構造体か、列挙の種類) の、欄を名前に結ぶ型紙と、書き方と読み方。
struct Body {
    pattern: TokenStream,
    methods: Methods,
}

/// 欄の集まり `fields` を `path` として書いて読む。書く欄が一つなら、区切らずにそのまま書く。
fn body(path: &TokenStream, fields: &Fields) -> Result<Body> {
    let (mut patterns, mut bounds, mut loads) = (Vec::new(), Vec::new(), Vec::new());
    for (member, field) in fields.members().zip(fields) {
        if let Some(value) = skipped(field)? {
            patterns.push(quote!(#member: _));
            loads.push(quote!(#member: #value));
        } else {
            let bound = format_ident!("field_{}", member);
            patterns.push(quote!(#member: #bound));
            loads.push(quote!(#member: ::sake_save::Save::load(#bound)?));
            bounds.push(bound);
        }
    }
    let (save, split) = match bounds.as_slice() {
        [only] => (quote!(::sake_save::Save::save(#only, out);), quote!(let #only = input;)),
        _ => (quote!(#(out.field(#bounds);)*), quote!(let [#(#bounds),*] = ::sake_save::fields(input)?;)),
    };
    Ok(Body { pattern: quote!(#path { #(#patterns),* }), methods: Methods { save, load: quote!(#split Ok(#path { #(#loads),* })) } })
}

/// 型の `save` と `load` の中身。
fn methods(input: &DeriveInput) -> Result<Methods> {
    let mut items = items(&input.attrs)?.into_iter();
    match (items.next(), items.next()) {
        (None, _) => plain(input),
        (Some(Item::Through(image)), None) => Ok(Methods {
            save: quote!(::sake_save::Save::save(&<#image as ::core::convert::From<&Self>>::from(self), out);),
            load: quote!(<Self as ::core::convert::TryFrom<#image>>::try_from(::sake_save::Save::load(input)?).map_err(|_| ::sake_save::LoadError::Malformed)),
        }),
        (Some(Item::Valid(valid)), None) => {
            let Methods { save, load } = plain(input)?;
            let load = quote! {
                let value: Self = { #load }?;
                if (#valid)(&value) { Ok(value) } else { Err(::sake_save::LoadError::Malformed) }
            };
            Ok(Methods { save, load })
        }
        (Some(_), _) => Err(Error::new(input.ident.span(), "型に付けるのは through か valid の一つだけ (skip は欄に付ける)")),
    }
}

/// 欄と種類の並びのとおりの、`save` と `load` の中身。
fn plain(input: &DeriveInput) -> Result<Methods> {
    match &input.data {
        Data::Struct(data) => {
            let Body { pattern, methods: Methods { save, load } } = body(&quote!(Self), &data.fields)?;
            Ok(Methods { save: quote!(let #pattern = self; #save), load })
        }
        Data::Enum(data) => {
            let (mut saves, mut loads) = (Vec::new(), Vec::new());
            for (tag, variant) in (0u64..).zip(&data.variants) {
                if !items(&variant.attrs)?.is_empty() {
                    return Err(Error::new(variant.span(), "列挙の種類には何も付けない"));
                }
                let name = &variant.ident;
                let Body { pattern, methods: Methods { save, load } } = body(&quote!(Self::#name), &variant.fields)?;
                saves.push(quote!(#pattern => { out.tag(#tag); #save }));
                loads.push(quote!(#tag => { #load }));
            }
            Ok(Methods {
                save: quote!(match self { #(#saves)* }),
                load: quote! {
                    let (tag, input) = ::sake_save::variant(input)?;
                    match tag { #(#loads)* _ => Err(::sake_save::LoadError::Malformed) }
                },
            })
        }
        Data::Union(_) => Err(Error::new(input.ident.span(), "共用体は保存できない")),
    }
}

/// 型の `sake_save::Save` を作る。
fn expand(mut input: DeriveInput) -> Result<TokenStream> {
    let Methods { save, load } = methods(&input)?;
    for param in input.generics.type_params_mut() {
        param.bounds.push(parse_quote!(::sake_save::Save));
    }
    let name = &input.ident;
    let (generics, arguments, bounds) = input.generics.split_for_impl();
    Ok(quote! {
        #[automatically_derived]
        impl #generics ::sake_save::Save for #name #arguments #bounds {
            fn save(&self, out: &mut ::sake_save::Writer) { #save }
            fn load(input: ::sake_save::Input<'_>) -> ::core::result::Result<Self, ::sake_save::LoadError> { #load }
        }
    })
}

/// 欄と種類の並びの順から、`sake_save::Save` の実装を作る。
#[proc_macro_derive(Save, attributes(save))]
pub fn derive_save(input: proc_macro::TokenStream) -> proc_macro::TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    match expand(input) {
        Ok(code) => code.into(),
        Err(error) => error.into_compile_error().into(),
    }
}
