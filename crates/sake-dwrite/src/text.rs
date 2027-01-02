//! IDWriteTextFormat の方法に貸す表と、引数の読み書き。方法は `sake-dwrite-core` にある。


use sake::win::step::Guest;
use super::format::{Format, Formats, Memory, Table};
use super::object::Kind;
use super::Dwrite;
use sake::end::End;
use sake::win::args::ComObject;
use sake::win::ctx::Ctx;

impl Table for Dwrite {
    fn format(&self, ComObject(this): ComObject) -> Option<&Format> {
        let kind = self.objects.kind_ref(this)?;
        if let Kind::Format(format) = kind {
            return Some(format);
        }
        if let Kind::Layout(layout) = kind { Some(&layout.format) } else { None }
    }

    fn format_mut(&mut self, ComObject(this): ComObject) -> Option<&mut Format> {
        match self.objects.kind_mut(this)? {
            Kind::Format(format) => Some(format),
            Kind::Layout(layout) => {
                layout.measured = None;
                Some(&mut layout.format)
            }
            Kind::Factory(_) | Kind::Sign(_) | Kind::Params(_) | Kind::Substitution(_) | Kind::Interop { .. } | Kind::Fallback { .. } | Kind::Collection { .. } | Kind::Family { .. } | Kind::List { .. } | Kind::Font { .. } | Kind::FontFace { .. } | Kind::File { .. } | Kind::Loader | Kind::Analyzer | Kind::Strings(_) => None,
        }
    }
}

/// 方法に貸すオブジェクトの表。
pub(super) fn formats<'a>(ctx: &'a mut Ctx<'_, '_, Dwrite>) -> Formats<'a> {
    Formats(ctx.dll_mut())
}

/// 方法に貸すオブジェクトの表と呼び出し元のメモリ。
pub(super) fn memory<'a>(ctx: &'a mut Ctx<'_, '_, Dwrite>) -> Memory<'a> {
    let process = ctx.process();
    let (dwrite, _, _, env) = ctx.layers();
    Memory { table: dwrite, guest: Guest::new(env, process) }
}

/// 名前の単位の数を、ゲストの 32 ビットの数で。
///
/// # 契約
/// - 拒む: 32 ビットに収まらなければ内部の不変条件の違反 (ゲストの 32 ビットの空間から読む名前は収まる)
/// - 後: 同じ数 @kani(dwrite_name_lengths) @test(sake::guests dwformat::the_default_host_matches_windows)
pub(super) fn measured(length: usize) -> Result<u32, End> {
    u32::try_from(length).map_err(|_| sake::win::state("名前の長さ"))
}
