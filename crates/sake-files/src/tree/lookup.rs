//! 名前からの引き当て。

use std::borrow::Cow;

use crate::{Answer, Failure, Manner, Refusal, Rules};
use crate::processes::Own;
use crate::name::{Part, parts, Step};

use super::Origin;
use super::{NodeId, SEARCH, Tree};
use super::node::{Body, End, Found, Held, Last, Magic};

impl Tree {
    /// `start` から名前をたどる。最後の区切りは `end` の通りに扱う。
    #[flux_rs::spec(fn(&mut Self, &Rules, Own, NodeId, &[u8], End) -> Result<Found, Failure>)]
    pub(crate) fn find(&mut self, rules: &Rules, who: Own, start: NodeId, path: &[u8], end: End) -> Answer<Found> {
        let mut rest = parts(rules, path)?;
        let root = self.root();
        let mut at = if path.starts_with(b"/") { root } else { start };
        let mut links = 0_u32;
        // (他のプロセスの根や居る所を通ると、その名前空間の繋ぎを渡る)
        let mut space = self.mounts.space_of(self.process);
        while let Some(Step { part, slash }) = rest.pop() {
            let is_last = rest.is_empty();
            let directory = self.directory(at)?;
            self.permit(at, who, SEARCH)?;
            let (last, node) = match part {
                Part::Here => (Last::Here, Some(at)),
                // (根より上へは上がらない。根の外から引き始めた名前は、本当の根まで上がれる)
                Part::Up => (Last::Up, Some(if at == root { root } else { self.parent_in(space, at)? })),
                Part::Named(name) => {
                    let node = directory.entry(&name).map(|id| self.mounts.cross(space, id));
                    // (`/proc` の居ないプロセスの番号は、たどると無い)
                    let looked_up = !is_last || matches!(end, End::Follow | End::Keep);
                    if node.is_none() && looked_up && self.names_nobody(at, name.bytes())? {
                        return Err(Refusal::NoEntry.into());
                    }
                    // (`/proc` の知らない名前と、`/proc` の中の名前そのものへの操作)
                    // (`/dev` に繋いだ所の名前は知っているので、Linux の順で断れる)
                    let named_itself = match node {
                        Some(id) => is_last && end == End::Parent && !self.is_mount_point_in(space, at, id)?,
                        None => true,
                    };
                    if named_itself {
                        // (`ns` の中は並ぶ名前だけで、無い名前は作れない。在る名前への操作は、ディレクトリの権限が断る)
                        if self.node(at)?.origin != Origin::NamespaceLinks {
                            self.plain(at)?;
                        } else if node.is_none() {
                            return Err(Refusal::NoEntry.into());
                        }
                    }
                    (Last::Named(name), node)
                }
                Part::Unusable => (Last::Unusable, None),
                Part::Long => {
                    let refusal = if self.node(at)?.names == 0 { Refusal::NoEntry } else { Refusal::TooLong };
                    match end {
                        End::Parent if is_last => (Last::Long(refusal), None),
                        End::Create | End::New if is_last && slash && refusal == Refusal::TooLong => return Err(Refusal::IsDirectory.into()),
                        End::Parent | End::Create | End::New | End::Follow | End::Keep => return Err(refusal.into()),
                    }
                }
            };
            if is_last && slash && matches!(end, End::Create | End::New) && matches!(last, Last::Named(_)) {
                return Err(Refusal::IsDirectory.into());
            }
            let Some(id) = node else {
                return if is_last { Ok(Found { parent: at, last, node: None, slash }) } else { Err(Refusal::NoEntry.into()) };
            };
            let follows = !is_last || match end {
                End::Follow | End::Create => true,
                End::Keep => slash,
                End::Parent | End::New => false,
            };
            let target = if follows {
                match &self.node(id)?.body {
                    Body::Link(to) => Some(Cow::Borrowed(to.as_ref())),
                    Body::Magic(Magic::Current) => Some(Cow::Owned(self.process.name())),
                    Body::Magic(magic @ Magic::CurrentThread) => Some(Cow::Owned(self.pointed(*magic)?)),
                    Body::Magic(Magic::Program(process)) => {
                        let program = self.program(*process)?.clone();
                        // (指すのは、いつも普通のファイル)
                        return if is_last && !slash { Ok(Found { parent: program.parent, node: Some(program.node), last: Last::Program(program), slash }) } else { Err(Refusal::NotDirectory.into()) };
                    }
                    Body::Magic(Magic::Namespace(namespace)) => {
                        let node = self.namespace_node(*namespace)?;
                        return if is_last && !slash { Ok(Found { parent: Tree::ROOT, node: Some(node), last: Last::Here, slash }) } else { Err(Refusal::NotDirectory.into()) };
                    }
                    Body::Magic(Magic::Guarded) => return Err(Refusal::Denied.into()),
                    Body::Magic(Magic::Unborn) => return Err(Refusal::NoEntry.into()),
                    Body::Magic(Magic::Root(process)) => {
                        let top = self.root_of(*process);
                        space = self.mounts.space_of(*process);
                        if is_last {
                            return Ok(Found { parent: self.parent_in(space, top)?, node: Some(top), last: Last::Here, slash });
                        }
                        at = top;
                        continue;
                    }
                    Body::Magic(Magic::Descriptor(Held::Unnamed(what))) => {
                        return if is_last && !slash { Err(Failure::Unnamed(*what)) } else { Err(Refusal::NotDirectory.into()) };
                    }
                    Body::Magic(Magic::Descriptor(Held::Node { node, description })) => {
                        let (node, description) = (*node, *description);
                        if self.is_directory(node)? {
                            if is_last {
                                return Ok(Found { parent: self.parent_in(space, node)?, node: Some(node), last: Last::Here, slash });
                            }
                            at = node;
                            continue;
                        }
                        if !is_last || slash {
                            return Err(Refusal::NotDirectory.into());
                        }
                        if let Body::Namespace(_) = self.node(node)?.body {
                            return Ok(Found { parent: Tree::ROOT, node: Some(node), last: Last::Here, slash });
                        }
                        let reference = self.opening(description).cloned().ok_or(Failure::Broken("開いたものを引いた名前が無い"))?;
                        return Ok(Found { parent: reference.parent, node: Some(node), last: Last::Opened(reference), slash });
                    }
                    Body::Magic(Magic::Place(process)) => {
                        let place = self.place(*process)?;
                        space = self.mounts.space_of(*process);
                        if is_last {
                            return Ok(Found { parent: self.parent_in(space, place)?, node: Some(place), last: Last::Here, slash });
                        }
                        at = place;
                        continue;
                    }
                    Body::File | Body::Directory(_) | Body::Device(_) | Body::Fifo | Body::Socket | Body::Told(..) | Body::Namespace(_) => None,
                }
            } else {
                None
            };
            if let Some(to) = target {
                links = links.saturating_add(1);
                if links > rules.links_max {
                    return Err(Refusal::TooManyLinks.into());
                }
                let mut target = parts(rules, &to)?;
                if let Some(end) = target.first_mut() {
                    end.slash |= slash;
                }
                rest.append(&mut target);
                if to.starts_with(b"/") {
                    at = root;
                }
                // (Linux は、たどれなくても、通ったリンクを読んだことにする)
                if rules.manner == Manner::Linux {
                    self.accessed(id, rules.reading)?;
                }
                continue;
            }
            if is_last {
                if slash && end != End::Parent && !self.is_directory(id)? {
                    return Err(Refusal::NotDirectory.into());
                }
                return Ok(Found { parent: at, last, node: Some(id), slash });
            }
            at = id;
        }
        // (`/` だけの名前か、根を指すリンク)
        Ok(Found { parent: at, last: Last::Root, node: Some(at), slash: true })
    }
}
