//! ファイルを変える手順: ディレクトリを作る、写す、移す、消す、空いている名前を探す。

use sake_num::{Absent, OrAbsent as _};
use sake::end::End;
use sake::host::{Change, HostPath};
use sake::text::Wtf8;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::kernel32::look::Kind;
use sake_kernel32::shellfile;
use sake_shell32_core::fileop::{self, Question};

use super::run::Run;
use crate::shell32::cases::Shell32Case;
use crate::shell32::Shell32;

/// 根からの部分 `parts` のディレクトリへの道をファイルが塞いでいれば返す番号、塞いでいなければ 0。
pub(super) fn blocked(ctx: &mut Ctx<'_, '_, Shell32>, parts: &[Wtf8]) -> Result<u32, End> {
    for length in 1..=parts.len() {
        let path = HostPath::new(parts.get(..length).absent_default(Absent::PastEnd).to_vec());
        if shellfile::look(&mut ctx.base(), &path)? == Some(Kind::File) {
            return Ok(fileop::blocked(length == parts.len()));
        }
    }
    Ok(0)
}

impl Run {
    /// `number` 番目 (1 から) の候補を `named` で作り、`target` が在れば在らない候補にする。
    pub(super) fn free_name(&self, ctx: &mut Ctx<'_, '_, Shell32>, target: HostPath, named: impl Fn(&[u16], u32) -> Vec<u16>) -> Result<HostPath, End> {
        let api = self.api;
        let Some((name, parents)) = target.parts().split_last() else {
            return Err(unsupported(api, Shell32Case::FileOperationShape));
        };
        let directory = HostPath::new(parents.to_vec());
        let name = name.to_units();
        let mut candidate = target.clone();
        for attempt in 1u32.. {
            if shellfile::look(&mut ctx.base(), &candidate)?.is_none() {
                break;
            }
            candidate = shellfile::child(&directory, &Wtf8::from_units(&named(&name, attempt)));
        }
        Ok(candidate)
    }

    /// 根からの部分 `parts` のディレクトリを、無いところから順に作る。道をファイルが塞いでいれば何も作らず番号を返す。
    pub(super) fn make(&self, ctx: &mut Ctx<'_, '_, Shell32>, parts: &[Wtf8]) -> Result<u32, End> {
        let blocked = blocked(ctx, parts)?;
        if blocked != 0 {
            return Ok(blocked);
        }
        let api = self.api;
        for length in 1..=parts.len() {
            let path = HostPath::new(parts.get(..length).absent_default(Absent::PastEnd).to_vec());
            if shellfile::look(&mut ctx.base(), &path)?.is_none() {
                self.ask(Question::MakeDirectory)?;
                let made = shellfile::apply(&mut ctx.base(), api, &path, Change::CreateDirectory)?;
                self.check(made)?;
            }
        }
        Ok(0)
    }

    /// ファイルか、ディレクトリを中身ごと写す (在るディレクトリには重ねる)。
    pub(super) fn copy(&self, ctx: &mut Ctx<'_, '_, Shell32>, from: &HostPath, kind: Kind, to: &HostPath) -> Result<(), End> {
        match kind {
            Kind::File => {
                if shellfile::look(&mut ctx.base(), to)?.is_some() {
                    self.ask(Question::Overwrite)?;
                }
                shellfile::unprotect(&mut ctx.base(), to);
                let copied = shellfile::copy_file(&mut ctx.base(), from, to)?;
                self.check(copied)
            }
            Kind::Directory => {
                if shellfile::look(&mut ctx.base(), to)? == Some(Kind::Directory) {
                    self.ask(Question::Overwrite)?;
                }
                // 自分の中へ写すときに作った先を写し続けないように、作る前に中身を読む。
                let children = shellfile::children(&mut ctx.base(), from)?;
                if self.make(ctx, to.parts())? != 0 {
                    return Err(unsupported(self.api, Shell32Case::FileOperationShape));
                }
                for (name, kind) in children {
                    self.copy(ctx, &shellfile::child(from, &name), kind, &shellfile::child(to, &name))?;
                }
                Ok(())
            }
        }
    }

    /// ファイルかディレクトリを移す (在るディレクトリには中身を重ねる)。
    pub(super) fn shift(&self, ctx: &mut Ctx<'_, '_, Shell32>, from: &HostPath, kind: Kind, to: &HostPath) -> Result<(), End> {
        let api = self.api;
        let present = shellfile::look(&mut ctx.base(), to)?;
        if present.is_some() {
            self.ask(Question::Overwrite)?;
        }
        if kind != Kind::Directory || present != Some(Kind::Directory) {
            let moved = shellfile::move_entry(&mut ctx.base(), api, from, to)?;
            return self.check(moved);
        }
        for (name, kind) in shellfile::children(&mut ctx.base(), from)? {
            self.shift(ctx, &shellfile::child(from, &name), kind, &shellfile::child(to, &name))?;
        }
        let removed = shellfile::apply(&mut ctx.base(), api, from, Change::RemoveDirectory)?;
        self.check(removed)
    }

    /// ファイルか、ディレクトリを中身ごと消す。
    pub(super) fn remove(&self, ctx: &mut Ctx<'_, '_, Shell32>, path: &HostPath, kind: Kind) -> Result<(), End> {
        let api = self.api;
        let change = match kind {
            Kind::File => {
                shellfile::unprotect(&mut ctx.base(), path);
                Change::RemoveFile
            }
            Kind::Directory => {
                for (name, kind) in shellfile::children(&mut ctx.base(), path)? {
                    self.remove(ctx, &shellfile::child(path, &name), kind)?;
                }
                Change::RemoveDirectory
            }
        };
        let removed = shellfile::apply(&mut ctx.base(), api, path, change)?;
        self.check(removed)
    }
}
