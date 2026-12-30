//! 引数の書き方。

use super::*;

impl Operand {
    /// 引数を文にする。書き先の精度に直して読むなら `target` がその精度。
    ///
    /// # 契約
    /// - 拒む: 倍精度の即値の字が長すぎれば [`Stop::Strange`]
    /// - 失敗: 変えうる text — 途中まで書く
    /// - 後: 符号・絶対値・値・精度・揃わない印の順。精度は、直して読むなら元と先の違うときだけ両方、他は 0 でなければ自分のもの @test(sake::guests d3dasm::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, &mut Text, Look, Numbers, Option<u32>) -> Result<(), Stop>)]
    pub fn write(&self, text: &mut Text, look: Look, numbers: Numbers, target: Option<u32>) -> Result<(), Stop> {
        if self.negative {
            text.push("-");
        }
        if self.absolute {
            text.push("|");
        }
        match &self.value {
            Value::Literal(values) => write_literal(text, look, numbers, values),
            Value::Wide(values) => write_wide(text, look, values)?,
            Value::Register { name, order, indexes, components } => {
                write_register(text, look, name, *order, indexes);
                text.push(components);
            }
        }
        match target {
            Some(target) if target != self.precision => text.mark(NOTE, &format!(" {{{} as {}}}", names::precision(self.precision), names::precision(target))),
            Some(_) | None if self.precision != 0 => text.mark(NOTE, &format!(" {{{}}}", names::precision(self.precision))),
            Some(_) | None => {}
        }
        if self.nonuniform {
            text.mark(NOTE, " { nonuniform }");
        }
        if self.absolute {
            text.push("|");
        }
        Ok(())
    }
}

/// 32 ビットの即値を文にする。
///
/// # 契約
/// - 後: `l(` と `)` の間に、小数か整数なら `, `、形から選ぶなら `,` で区切った値 @test(sake::guests d3dasm::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Text, Look, Numbers, &[u32]))]
fn write_literal(text: &mut Text, look: Look, numbers: Numbers, values: &[u32]) {
    let shown: Vec<String> = values.iter().map(|&value| number(numbers, look.has(Style::Hex), value)).collect();
    text.push("l");
    let shown = format!("({})", shown.join(if numbers == Numbers::Guess { "," } else { ", " }));
    text.mark(LITERAL, &shown);
}

/// 64 ビットの即値を文にする。
///
/// # 契約
/// - 拒む: 字が [`WIDE`] を越えれば [`Stop::Strange`] (Windows は後ろの引数の番号も失う)
/// - 後: `d(` と `)` の間に、4 語なら `l` の付いた 2 つの倍精度、1 語なら単精度として読んだ値。16 進なら語のまま @test(sake::guests d3dasm::the_default_host_matches_windows)
/// - 失敗: 変えうる text — 途中まで書く
#[flux_rs::spec(fn(&mut Text, Look, &[u32]) -> Result<(), Stop>)]
fn write_wide(text: &mut Text, look: Look, values: &[u32]) -> Result<(), Stop> {
    let shown = match values {
        _ if look.has(Style::Hex) => values.iter().map(|value| format!("0x{value:08x}")).collect::<Vec<_>>().join(", "),
        &[a, b, c, d] => {
            let [first, second] = [(a, b), (c, d)].map(|(low, high)| double(u64::from(low) | u64::from(high) << 32));
            format!("{first}l, {second}l")
        }
        _ => values.iter().map(|&value| single(value)).collect::<Vec<_>>().join(", "),
    };
    if shown.len() > WIDE {
        return Err(Stop::Strange);
    }
    text.push("d");
    text.mark(LITERAL, &format!("({shown})"));
    Ok(())
}

/// レジスタの名前と番号を文にする。
///
/// # 契約
/// - 後: 名前と、並べ方のとおりの番号。5.1 の版の資源は大文字 @test(sake::guests d3dasm::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Text, Look, &str, Order, &[Index]))]
fn write_register(text: &mut Text, look: Look, name: &str, order: Order, indexes: &[Index]) {
    if look.ranged && matches!(name, "t" | "s" | "u" | "cb") { text.push(&name.to_ascii_uppercase()) } else { text.push(name) }
    for (place, index) in indexes.iter().enumerate() {
        let boxed = match order {
            Order::Joined => false,
            Order::Boxed => indexes.len() > 1,
            Order::Array => place > 0,
            Order::This => place > 0 || indexes.len() == 1,
        };
        match index {
            Index::Fixed(number) if boxed => text.push(&format!("[{}]", decimal(*number))),
            Index::Fixed(number) => text.push(&decimal(*number)),
            Index::Wide => {}
            Index::Moved(mover, offset) => {
                text.push("[");
                write_mover(text, *mover);
                text.push(&format!(" + {}]", decimal(*offset)));
            }
        }
    }
}

/// 番号に足すレジスタを文にする。
///
/// # 契約
/// - 後: 名前・番号・要素・精度。二つ目の番号は `x` なら `[]` の中 @test(sake::guests d3dasm::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Text, Mover))]
fn write_mover(text: &mut Text, mover: Mover) {
    let Mover { name, register, second, component, precision } = mover;
    let register = decimal(register);
    text.push(&match second {
        None => format!("{name}{register}"),
        Some(second) if name == "x" => format!("{name}{register}[{}]", decimal(second)),
        Some(second) => format!("{name}_{}_{register}", decimal(second)),
    });
    text.push(".");
    text.push(component);
    if precision != 0 {
        text.mark(NOTE, &format!(" {{{}}}", names::precision(precision)));
    }
}
