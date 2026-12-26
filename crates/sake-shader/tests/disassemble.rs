//! 入れ物と逆アセンブルの性質: 組み立てた命令の木は、模型の書く行と同じ文になる。

#[cfg(test)]
mod disassemble {
    use proptest::prelude::*;
    use sake_mem::guest::Va;
    use sake_shader::container::{Chunk, Container};
    use sake_shader::disassemble::{Look, text};
    use sake_shader::dxbc;
    use sake_shader::reflection::{Reflection, Unread};
    use std::fmt::Write as _;

    /// 区画の印と中身。
    type Part = ([u8; 4], Vec<u8>);
    /// 色を付ける旗。
    const COLORED: u32 = 0x1;
    /// 番号を付ける旗。
    const NUMBERED: u32 = 0x4;
    /// 位置を付ける旗。
    const PLACED: u32 = 0x20;
    /// 見出しを書かない旗。
    const BARE: u32 = 0x40;

    /// `at` の語。
    fn word(bytes: &[u8], at: u32) -> Option<u32> {
        let (word, _) = bytes.get(usize::try_from(at).ok()?..)?.split_first_chunk::<4>()?;
        Some(u32::from_le_bytes(*word))
    }

    /// 区画 `parts` の入れ物。
    fn container(parts: &[Part]) -> Option<Container> {
        let borrowed: Vec<_> = parts.iter().map(|(tag, body)| (*tag, body.as_slice())).collect();
        let bytes = dxbc::assemble(&borrowed)?;
        let chunks = parts.iter().zip(0u32..).map(|((tag, _), index)| {
            let at = word(&bytes, index.checked_mul(4)?.checked_add(32)?)?;
            Some(Chunk { tag: *tag, body: at.checked_add(8)?, size: word(&bytes, at.checked_add(4)?)? })
        }).collect::<Option<Vec<_>>>()?;
        Some(Container { data: Va::new(0x1000), total: u32::try_from(bytes.len()).ok()?, chunks, bytes })
    }

    fn bytes(words: &[u32]) -> Vec<u8> {
        words.iter().flat_map(|word| word.to_le_bytes()).collect()
    }

    /// 命令。
    #[derive(Clone, Debug)]
    enum Node {
        Move { target: u32, mask: u32, source: u32, swizzle: [u32; 4] },
        Add { target: u32, mask: u32, source: u32, swizzle: [u32; 4] },
        Return,
        If { wanted: bool, register: u32, component: u32, body: Vec<Node>, other: Option<Vec<Node>> },
        Loop(Vec<Node>),
        Switch { register: u32, component: u32, body: Vec<Node> },
    }

    fn node() -> impl Strategy<Value = Node> {
        let plain = (any::<bool>(), 0..4096u32, 1..16u32, 0..4096u32, prop::array::uniform4(0..4u32)).prop_map(|(add, target, mask, source, swizzle)| {
            if add { Node::Add { target, mask, source, swizzle } } else { Node::Move { target, mask, source, swizzle } }
        });
        let leaf = prop_oneof![4 => plain, 1 => Just(Node::Return)];
        leaf.prop_recursive(4, 24, 4, |inner| {
            let body = prop::collection::vec(inner, 0..4);
            prop_oneof![
                (any::<bool>(), 0..64u32, 0..4u32, body.clone(), prop::option::of(body.clone())).prop_map(|(wanted, register, component, body, other)| Node::If { wanted, register, component, body, other }),
                body.clone().prop_map(Node::Loop),
                (0..64u32, 0..4u32, body).prop_map(|(register, component, body)| Node::Switch { register, component, body }),
            ]
        })
    }

    /// 命令の語と、模型の行 (字下げの深さ・語の位置・文)。
    #[derive(Default)]
    struct Listing {
        words: Vec<u32>,
        rows: Vec<(usize, usize, String)>,
    }

    /// 要素の字。
    fn letter(component: u32) -> char {
        match component {
            0 => 'x',
            1 => 'y',
            2 => 'z',
            _ => 'w',
        }
    }

    /// 書く成分の字。
    fn letters(mask: u32) -> String {
        (0..4u32).filter(|at| mask >> at & 1 != 0).map(letter).collect()
    }

    /// 読む成分の語の欄と字。
    fn picks(swizzle: [u32; 4]) -> (u32, String) {
        let [x, y, z, w] = swizzle;
        (x << 4 | y << 6 | z << 8 | w << 10, swizzle.map(letter).into_iter().collect())
    }

    impl Listing {
        /// 番号 `opcode` の命令を、語 `operands` と行 `text` で足す。
        fn push(&mut self, depth: usize, opcode: u32, operands: &[u32], text: String) {
            // 位置は、版と長さの二語の後から。
            self.rows.push((depth, self.words.len().saturating_add(2), text));
            let length = u32::try_from(operands.len()).unwrap_or(u32::MAX).saturating_add(1);
            self.words.push(length << 24 | opcode);
            self.words.extend_from_slice(operands);
        }

        fn nodes(&mut self, nodes: &[Node], depth: usize) {
            let inner = depth.saturating_add(1);
            for node in nodes {
                match node {
                    Node::Move { target, mask, source, swizzle } => {
                        let (field, read) = picks(*swizzle);
                        self.push(depth, 0x36, &[0x0010_0002 | mask << 4, *target, 0x0010_0006 | field, *source], format!("mov r{target}.{}, r{source}.{read}", letters(*mask)));
                    }
                    Node::Add { target, mask, source, swizzle } => {
                        let (field, read) = picks(*swizzle);
                        let read = format!("r{source}.{read}");
                        self.push(depth, 0, &[0x0010_0002 | mask << 4, *target, 0x0010_0006 | field, *source, 0x0010_0006 | field, *source], format!("add r{target}.{}, {read}, {read}", letters(*mask)));
                    }
                    Node::Return => self.push(depth, 0x3E, &[], "ret ".to_owned()),
                    Node::If { wanted, register, component, body, other } => {
                        self.push(depth, 0x1F | u32::from(*wanted) << 18, &[0x0010_000A | component << 4, *register], format!("if_{} r{register}.{}", if *wanted { "nz" } else { "z" }, letter(*component)));
                        self.nodes(body, inner);
                        if let Some(other) = other {
                            self.push(depth, 0x12, &[], "else ".to_owned());
                            self.nodes(other, inner);
                        }
                        self.push(depth, 0x15, &[], "endif ".to_owned());
                    }
                    Node::Loop(body) => {
                        self.push(depth, 0x30, &[], "loop ".to_owned());
                        self.nodes(body, inner);
                        self.push(depth, 0x16, &[], "endloop ".to_owned());
                    }
                    Node::Switch { register, component, body } => {
                        self.push(depth, 0x4C, &[0x0010_000A | component << 4, *register], format!("switch r{register}.{}", letter(*component)));
                        self.nodes(body, inner);
                        self.push(depth, 0x17, &[], "endswitch ".to_owned());
                    }
                }
            }
        }

        /// 版 4.0 のピクセルシェーダーの本体。
        fn body(&self) -> Vec<u8> {
            let length = u32::try_from(self.words.len()).unwrap_or(u32::MAX).saturating_add(2);
            bytes(&[&[0x40, length], self.words.as_slice()].concat())
        }

        /// 旗 `flags` の模型の文。
        fn written(&self, flags: u32) -> Result<String, std::fmt::Error> {
            let [numbered, placed] = [NUMBERED, PLACED].map(|flag| flags & flag != 0);
            let mut out = String::new();
            out.push_str(if numbered { "      " } else { "" });
            out.push_str(if placed { "0x00000000: " } else { "" });
            out.push_str("ps_4_0\n");
            for ((depth, at, text), number) in self.rows.iter().zip(0u32..) {
                if numbered {
                    write!(out, "{number:>4}{} ", if placed { ' ' } else { ':' })?;
                }
                if placed {
                    write!(out, "0x{:08X}: ", at.saturating_mul(4))?;
                }
                writeln!(out, "{}{text}", "  ".repeat(*depth))?;
            }
            Ok(out)
        }
    }

    fn listing(nodes: &[Node]) -> Listing {
        let mut listing = Listing::default();
        listing.nodes(nodes, 0);
        listing
    }

    /// 文から色の印を除いた文。
    fn plain(colored: &str) -> String {
        colored.split('<').enumerate().map(|(index, piece)| if index == 0 { piece } else { piece.split_once('>').map_or("", |(_, rest)| rest) }).collect()
    }

    /// 終わりの NUL を除いた文。
    fn shown(parts: &[Part], flags: u32) -> Option<String> {
        let out = text(&container(parts)?, Look::of(flags)?, b"").ok()?;
        String::from_utf8(out.strip_suffix(&[0])?.to_vec()).ok()
    }

    /// 欄の無い入出力の並び。
    fn empty(tag: [u8; 4]) -> Part {
        (tag, bytes(&[0, 8]))
    }

    proptest! {
        /// 番号・位置・字下げのどの旗でも、命令の木の文は模型の行と同じ。色の印を除けば色の無い文と同じ。
        #[test]
        fn programs_read_like_the_model(nodes in prop::collection::vec(node(), 0..5), numbered: bool, placed: bool) {
            let listing = listing(&nodes);
            let flags = BARE | if numbered { NUMBERED } else { 0 } | if placed { PLACED } else { 0 };
            let parts = [(*b"SHDR", listing.body())];
            let out = shown(&parts, flags);
            prop_assert_eq!(&out, &listing.written(flags).ok());
            prop_assert_eq!(shown(&parts, flags | COLORED).as_deref().map(plain), out);
        }

        /// 見出しを書く文は、見出し・本文・命令の数の順。入出力の欄が無ければ見出しは付かない。
        #[test]
        fn the_heading_goes_around_the_body(nodes in prop::collection::vec(node(), 0..5), slots: u32, extra: bool) {
            let listing = listing(&nodes);
            let Ok(body) = listing.written(0) else { return Err(TestCaseError::fail("模型の文")) };
            let alone = [(*b"SHDR", listing.body())];
            prop_assert_eq!(shown(&alone, 0), Some(body.clone()));
            let mut statistics = [0; 29];
            statistics[0] = slots;
            let mut parts = vec![empty(*b"ISGN"), empty(*b"OSGN"), (*b"SHDR", listing.body()), (*b"STAT", bytes(&statistics))];
            if extra {
                parts.push((*b"SPDB", Vec::new()));
                prop_assert_eq!(shown(&parts, 0), None);
                return Ok(());
            }
            let out = shown(&parts, 0);
            let tail = format!("{body}// Approximately {} instruction slots used\n", slots.cast_signed());
            let heading = out.as_deref().and_then(|out| out.strip_suffix(tail.as_str()));
            prop_assert!(heading.is_some_and(|heading| !heading.is_empty() && heading.lines().all(|line| line.starts_with("//"))), "{:?}", out);
        }

        /// どんな語の本体も止まらずに文か理由になり、文は NUL で終わる。
        #[test]
        fn any_body_is_answered(version in prop_oneof![Just(0x40u32), Just(0x51), any::<u32>()], tokens in prop::collection::vec(prop_oneof![(0..256u32, 1..6u32, any::<u32>()).prop_map(|(number, length, extra)| length << 24 | number | extra & 0x8000_7800), any::<u32>()], 0..40), flags in 0..0x100u32) {
            let length = u32::try_from(tokens.len()).unwrap_or(u32::MAX).saturating_add(2);
            let words = [&[version, length], tokens.as_slice()].concat();
            let Some(container) = container(&[(*b"SHEX", bytes(&words))]) else { return Err(TestCaseError::fail("小さい入れ物")) };
            if let Some(look) = Look::of(flags) && let Ok(out) = text(&container, look, b"") {
                prop_assert_eq!(out.last(), Some(&0));
            }
        }

        /// 区画は、望む印の順、同じ印なら表の順で最初のもの。
        #[test]
        fn the_first_wanted_part_is_found(tags in prop::collection::vec(0..4u8, 0..8), wanted in prop::collection::vec(0..5u8, 0..4)) {
            let parts: Vec<Part> = tags.iter().zip(0u8..).map(|(tag, index)| ([*tag; 4], vec![index])).collect();
            let Some(container) = container(&parts) else { return Err(TestCaseError::fail("小さい入れ物")) };
            let order: Vec<_> = wanted.iter().map(|tag| [*tag; 4]).collect();
            let found = container.find(&order);
            // 望む印の中での順位と、表の中での順位が一番小さいもの。
            let best = tags.iter().zip(0u8..).filter_map(|(tag, index)| Some((wanted.iter().position(|one| one == tag)?, index))).min();
            prop_assert_eq!(found.map(|found| container.body(found).text(0).map(<[u8]>::to_vec)).is_some(), best.is_some());
            let body = found.and_then(|found| container.bytes.get(usize::try_from(found.body).ok()?));
            prop_assert_eq!(body.copied(), best.map(|(_, index)| index));
        }

        /// 作り手の名前の番地だけが、入れ物の写しの置き場所と一緒に動く。
        #[test]
        fn only_the_creator_moves_with_the_block(version in 0x40..0x42u32, flags: u32, creator in "[A-Za-z ]{1,12}", named: bool, blocks in prop::array::uniform2(prop_oneof![any::<u32>(), 0xFFFF_FF00..=u32::MAX])) {
            let mut parts = vec![(*b"SHDR", bytes(&[version, 2])), empty(*b"ISGN"), empty(*b"OSGN")];
            if named {
                let mut body = bytes(&[0, 28, 0, 28, version, flags, 28]);
                body.extend(creator.bytes());
                body.extend([0; 4]);
                parts.push((*b"RDEF", body));
            }
            let Some(container) = container(&parts) else { return Err(TestCaseError::fail("小さい入れ物")) };
            let Ok(shader) = Reflection::read(&container) else { return Err(TestCaseError::fail("読める入れ物")) };
            let place = container.find(&[*b"RDEF"]).map(|chunk| chunk.body.saturating_add(28));
            for block in blocks {
                let mut expected = [0; 38];
                expected[0] = version;
                expected[1] = place.map_or(0, |place| block.wrapping_add(place));
                expected[2] = if named { flags } else { 0 };
                prop_assert_eq!(shader.described(block), expected);
            }
        }

        /// 本体か入出力の区画が欠ければ、読めない入れ物。
        #[test]
        fn every_needed_part_is_missed(missing in 0..3usize) {
            let mut parts = vec![(*b"SHDR", bytes(&[0x40, 2])), empty(*b"ISGN"), empty(*b"OSGN")];
            parts.remove(missing);
            let read = container(&parts).map(|container| Reflection::read(&container).err());
            prop_assert!(matches!(read, Some(Some(Unread::Missing))));
        }
    }
}
