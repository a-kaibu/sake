//! `#[derive(Save)]`: 欄と種類に付けた番号から、`sake_save::Save` の書き方と読み方を作る。
//!
//! 番号の無い欄、重なった番号、番号を使い回した欄は、コンパイルの誤りになる。使い方は `sake_save` の説明にある。

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::parse::{Parse, ParseStream};
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::{Attribute, Data, DeriveInput, Error, Expr, Fields, Ident, LitInt, Result, Token, Type, parse_macro_input, parse_quote};

/// `#[save(..)]` の中の一つ。
enum Item {
    /// 欄か種類の番号。
    Number(LitInt),
    /// この欄の無い保存に入れる値。
    Absent(Expr),
    /// 書かない欄に、読み込みのときに入れる値。
    Skip(Expr),
    /// やめた欄の番号。
    Retired(Vec<LitInt>),
    /// 一つだけの欄を、番号を付けずにそのまま書く。
    Transparent(Ident),
    /// 代わりに書く型。型の約束は、この型からの `TryFrom` が確かめる。
    Through(Type),
    /// 読んだ値が型の約束を守るかを確かめる関数 (`fn(&Self) -> bool`)。
    Valid(Expr),
}

impl Parse for Item {
    fn parse(input: ParseStream<'_>) -> Result<Item> {
        if input.peek(LitInt) {
            return Ok(Item::Number(input.parse()?));
        }
        let name: Ident = input.parse()?;
        match name.to_string().as_str() {
            "absent" => {
                input.parse::<Token![=]>()?;
                Ok(Item::Absent(input.parse()?))
            }
            "skip" => {
                input.parse::<Token![=]>()?;
                Ok(Item::Skip(input.parse()?))
            }
            "retired" => {
                let numbers;
                syn::parenthesized!(numbers in input);
                Ok(Item::Retired(Punctuated::<LitInt, Token![,]>::parse_terminated(&numbers)?.into_iter().collect()))
            }
            "through" => {
                input.parse::<Token![=]>()?;
                Ok(Item::Through(input.parse()?))
            }
            "valid" => {
                input.parse::<Token![=]>()?;
                Ok(Item::Valid(input.parse()?))
            }
            "transparent" => Ok(Item::Transparent(name)),
            _ => Err(Error::new(name.span(), "番号・absent・skip・retired・transparent・through・valid のどれかを書く")),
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

/// 型か種類に付けたもの。
#[derive(Default)]
struct Outer {
    number: Option<LitInt>,
    retired: Vec<LitInt>,
    transparent: Option<Ident>,
    through: Option<Type>,
    valid: Option<Expr>,
}

/// 型か種類の `#[save(..)]` を読む。
fn outer(attrs: &[Attribute]) -> Result<Outer> {
    let mut outer = Outer::default();
    for item in items(attrs)? {
        match item {
            Item::Number(number) if outer.number.is_none() => outer.number = Some(number),
            Item::Number(number) => return Err(Error::new(number.span(), "番号は一つだけ付ける")),
            Item::Retired(numbers) => outer.retired.extend(numbers),
            Item::Transparent(word) => outer.transparent = Some(word),
            Item::Through(image) => outer.through = Some(image),
            Item::Valid(check) => outer.valid = Some(check),
            Item::Absent(value) | Item::Skip(value) => return Err(Error::new(value.span(), "absent と skip は欄に付ける")),
        }
    }
    Ok(outer)
}

/// 欄の書き方。
enum Way {
    /// 番号を付けて書く。無い保存に入れる値があれば持つ。
    Numbered(LitInt, Option<Expr>),
    /// 書かない。読み込みはこの値を入れる。
    Skipped(Expr),
}

/// 欄の `#[save(..)]` を読む。
fn way(field: &syn::Field) -> Result<Way> {
    let (mut number, mut absent, mut skip) = (None, None, None);
    for item in items(&field.attrs)? {
        match item {
            Item::Number(value) if number.is_none() => number = Some(value),
            Item::Absent(value) if absent.is_none() => absent = Some(value),
            Item::Skip(value) if skip.is_none() => skip = Some(value),
            Item::Number(_) | Item::Absent(_) | Item::Skip(_) => return Err(Error::new(field.span(), "同じものを二度書いている")),
            Item::Retired(_) | Item::Transparent(_) | Item::Through(_) | Item::Valid(_) => {
                return Err(Error::new(field.span(), "retired・transparent・through・valid は型に付ける"));
            }
        }
    }
    match (number, absent, skip) {
        (Some(number), absent, None) => Ok(Way::Numbered(number, absent)),
        (None, None, Some(value)) => Ok(Way::Skipped(value)),
        (None, _, None) => Err(Error::new(field.span(), "保存する欄に番号が無い: #[save(番号)] を付けるか、数え直せる値なら #[save(skip = 値)] を付ける")),
        (Some(_), _, Some(_)) | (None, Some(_), Some(_)) => Err(Error::new(field.span(), "skip の欄は番号も absent も持たない")),
    }
}

/// 番号が重なっていないことを確かめる。
fn distinct<'a>(numbers: impl Iterator<Item = &'a LitInt>) -> Result<()> {
    let mut seen = Vec::new();
    for number in numbers {
        let value: u64 = number.base10_parse()?;
        if seen.contains(&value) {
            return Err(Error::new(number.span(), "番号が重なっている (やめた欄の番号も使い回さない)"));
        }
        seen.push(value);
    }
    Ok(())
}

/// 欄の集まり一つ (構造体か、列挙の種類) の、書き方と読み方。
struct Body {
    /// 欄を名前に結ぶ型紙。
    pattern: TokenStream,
    /// 結んだ欄を `out` へ書く。
    save: TokenStream,
    /// `input` から欄を読んで組み立てる。
    load: TokenStream,
    /// 欄の番号と、値の形。
    shape: TokenStream,
}

/// 欄の集まり `fields` を `path` として書いて読む。
fn body(path: &TokenStream, fields: &Fields, retired: &[LitInt]) -> Result<Body> {
    let mut numbers = Vec::new();
    let (mut patterns, mut saves, mut slots, mut loads, mut shapes) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for (member, field) in fields.members().zip(fields) {
        let bound = format_ident!("field_{}", member);
        match way(field)? {
            Way::Numbered(number, absent) => {
                patterns.push(quote!(#member: #bound));
                saves.push(quote!(out.field(#number, #bound);));
                let (kind, ty) = (if absent.is_some() { quote!(Optional) } else { quote!(Always) }, &field.ty);
                shapes.push(quote!((#number, ::sake_save::shape::Field::#kind(<#ty as ::sake_save::Save>::shape(shapes)))));
                loads.push(if let Some(value) = absent {
                    quote!(#member: match #bound { Some(part) => ::sake_save::Save::load(part)?, None => #value })
                } else {
                    quote!(#member: ::sake_save::required(#bound)?)
                });
                slots.push(bound);
                numbers.push(number);
            }
            Way::Skipped(value) => {
                patterns.push(quote!(#member: _));
                loads.push(quote!(#member: #value));
            }
        }
    }
    distinct(numbers.iter().chain(retired))?;
    Ok(Body {
        pattern: quote!(#path { #(#patterns),* }),
        save: quote!(#(#saves)*),
        load: quote! {
            let [#(#slots),*] = ::sake_save::fields(input, [#(#numbers),*], &[#(#retired),*])?;
            Ok(#path { #(#loads),* })
        },
        shape: quote!(::sake_save::shape::Shape::fields([#(#shapes),*], &[#(#retired),*])),
    })
}

/// 型の `save` と `load` と `shape` の中身。
struct Methods {
    save: TokenStream,
    load: TokenStream,
    shape: TokenStream,
}

/// 一つだけの欄をそのまま書く型。
fn transparent(fields: &Fields, word: &Ident) -> Result<Methods> {
    let mut members = fields.members().zip(fields);
    let (Some((member, field)), None) = (members.next(), members.next()) else {
        return Err(Error::new(word.span(), "transparent は欄が一つの構造体に付ける"));
    };
    if !items(&field.attrs)?.is_empty() {
        return Err(Error::new(field.span(), "transparent の欄には番号を付けない"));
    }
    let ty = &field.ty;
    Ok(Methods {
        save: quote!(::sake_save::Save::save(&self.#member, out);),
        load: quote!(Ok(Self { #member: ::sake_save::Save::load(input)? })),
        shape: quote!(<#ty as ::sake_save::Save>::shape(shapes)),
    })
}

/// 型の `save` と `load` と `shape` の中身。
fn methods(input: &DeriveInput) -> Result<Methods> {
    let Outer { number, retired, transparent: bare, through, valid } = outer(&input.attrs)?;
    if let Some(number) = number {
        return Err(Error::new(number.span(), "番号は欄か列挙の種類に付ける"));
    }
    if let Some(image) = through {
        if bare.is_some() || !retired.is_empty() || valid.is_some() {
            return Err(Error::new(image.span(), "through は単独で付ける"));
        }
        return Ok(Methods {
            save: quote!(::sake_save::Save::save(&<#image as ::core::convert::From<&Self>>::from(self), out);),
            load: quote!(<Self as ::core::convert::TryFrom<#image>>::try_from(::sake_save::Save::load(input)?).map_err(|_| ::sake_save::LoadError::Malformed)),
            shape: quote!(<#image as ::sake_save::Save>::shape(shapes)),
        });
    }
    let Methods { save, load, shape } = numbered(input, bare, &retired)?;
    let load = match valid {
        None => load,
        Some(valid) => quote! {
            let value: Self = { #load }?;
            if (#valid)(&value) { Ok(value) } else { Err(::sake_save::LoadError::Malformed) }
        },
    };
    Ok(Methods { save, load, shape })
}

/// 名前の付いた型の形。自分を含む型も、二度目は名前だけになる。
fn defined(shape: &TokenStream) -> TokenStream {
    quote! {
        if let Some(known) = shapes.known::<Self>() {
            return known;
        }
        let shape = #shape;
        shapes.define::<Self>(shape)
    }
}

/// 欄と種類の番号のとおりの、`save` と `load` と `shape` の中身。
fn numbered(input: &DeriveInput, bare: Option<Ident>, retired: &[LitInt]) -> Result<Methods> {
    match (&input.data, bare) {
        (Data::Struct(data), Some(word)) if retired.is_empty() => transparent(&data.fields, &word),
        (Data::Struct(data), None) => {
            let Body { pattern, save, load, shape } = body(&quote!(Self), &data.fields, retired)?;
            Ok(Methods { save: quote!(let #pattern = self; #save), load, shape: defined(&shape) })
        }
        (Data::Enum(data), None) if retired.is_empty() => {
            let mut tags = Vec::new();
            let (mut saves, mut loads, mut shapes) = (Vec::new(), Vec::new(), Vec::new());
            for variant in &data.variants {
                let outer = outer(&variant.attrs)?;
                let (Some(tag), None, None, None) = (outer.number, outer.transparent, outer.through, outer.valid) else {
                    return Err(Error::new(variant.span(), "列挙の種類には番号を付ける (transparent と through と valid は型に付ける)"));
                };
                let name = &variant.ident;
                let Body { pattern, save, load, shape } = body(&quote!(Self::#name), &variant.fields, &outer.retired)?;
                saves.push(quote!(#pattern => out.variant(#tag, |out| { #save })));
                loads.push(quote!(#tag => { #load }));
                shapes.push(quote!((#tag, #shape)));
                tags.push(tag);
            }
            distinct(tags.iter())?;
            Ok(Methods {
                save: quote!(match self { #(#saves,)* }),
                load: quote! {
                    let (tag, input) = ::sake_save::variant(input)?;
                    match tag { #(#loads)* _ => Err(::sake_save::LoadError::Newer) }
                },
                shape: defined(&quote!(::sake_save::shape::Shape::kinds([#(#shapes),*]))),
            })
        }
        (Data::Struct(_) | Data::Enum(_), _) => Err(Error::new(
            input.ident.span(),
            "transparent は構造体だけに単独で付ける。列挙の種類は、前の保存が読めなくなるのでやめられない (retired は構造体と種類の欄に使う)",
        )),
        (Data::Union(_), _) => Err(Error::new(input.ident.span(), "共用体は保存できない")),
    }
}

/// 型の `sake_save::Save` を作る。
fn expand(mut input: DeriveInput) -> Result<TokenStream> {
    let Methods { save, load, shape } = methods(&input)?;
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
            fn shape(shapes: &::sake_save::shape::Shapes) -> ::sake_save::shape::Shape { #shape }
        }
    })
}

/// 欄と種類に付けた番号から、`sake_save::Save` の実装を作る。
#[proc_macro_derive(Save, attributes(save))]
pub fn derive_save(input: proc_macro::TokenStream) -> proc_macro::TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    match expand(input) {
        Ok(code) => code.into(),
        Err(error) => error.into_compile_error().into(),
    }
}
