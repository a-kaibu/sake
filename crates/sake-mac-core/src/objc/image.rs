//! 実行ファイルの Objective-C の表 (ファイルの番地) から、置いた後の番地で登録するクラスとカテゴリを作る。

mod loading;

use sake_macho::{Class, Method, Objc, Target};

use super::{Definition, Extension, Ivar, Methods};

/// `objc` を `slide` だけずらして置くときの、登録するクラスとカテゴリ。`import` は取り込みの番号からの番地。
///
/// # 契約
/// - 拒む: 番地を決められない取り込みなら、その番号 @test(sake-mac-core objc::image::tests::addresses_are_moved)
/// - 後: ファイルの番地は `slide` だけ足し、取り込みは `import` の番地に足す数を足したもの @test(sake-mac-core objc::image::tests::addresses_are_moved)
///
/// # Errors
/// 上の拒む条件なら取り込みの番号。
pub fn definitions(objc: &Objc<'_>, slide: u64, import: impl Fn(usize) -> Option<u64>) -> Result<(Vec<Definition>, Vec<Extension>), usize> {
    let moved = |at: u64| at.wrapping_add(slide);
    let address = |target: Target| match target {
        Target::Local(at) => Ok(moved(at)),
        Target::Import { import: number, addend } => import(number).map(|at| at.wrapping_add(addend)).ok_or(number),
    };
    let methods = |list: &[Method<'_>]| -> Methods {
        let mut methods = Vec::new();
        for method in list {
            methods.push((method.name.to_vec(), moved(method.imp)));
        }
        methods
    };
    let definition = |class: &Class<'_>| -> Result<Definition, usize> {
        let mut ivars = Vec::new();
        for ivar in &class.ivars {
            ivars.push(Ivar { name: ivar.name.to_vec(), slot: moved(ivar.slot), offset: ivar.offset, alignment: ivar.alignment });
        }
        Ok(Definition {
            at: moved(class.at),
            meta: moved(class.meta),
            superclass: match class.superclass {
                None => None,
                Some(target) => Some(address(target)?),
            },
            name: class.name.to_vec(),
            instance_start: class.instance_start,
            instance_size: class.instance_size,
            methods: methods(&class.methods),
            class_methods: methods(&class.class_methods),
            ivars,
        })
    };
    let mut classes = Vec::new();
    for class in &objc.classes {
        classes.push(definition(class)?);
    }
    let mut extensions = Vec::new();
    for category in &objc.categories {
        extensions.push(Extension { class: address(category.class)?, methods: methods(&category.methods), class_methods: methods(&category.class_methods) });
    }
    Ok((classes, extensions))
}

pub use loading::{Loading, load_methods};

#[cfg(test)]
mod tests;
