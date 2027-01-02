//! 引いた答えを、HOSTENT・SERVENT・PROTOENT とその指す先に並べる。
//!
//! 構造体の後に、別名の番地の列、住所の番地の列、住所、文字列を置く。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_winapi::word::Word;

/// 並べる答え。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Record {
    /// HOSTENT。
    Host {
        /// h_name。
        name: Vec<u8>,
        /// h_aliases。
        aliases: Vec<Vec<u8>>,
        /// h_addrtype。
        family: u16,
        /// h_addr_list (どれも同じ長さで、その長さが h_length)。
        addresses: Vec<Vec<u8>>,
    },
    /// SERVENT。
    Service {
        /// s_name。
        name: Vec<u8>,
        /// s_aliases。
        aliases: Vec<Vec<u8>>,
        /// s_port (ホストの順)。
        port: u16,
        /// s_proto。
        protocol: Vec<u8>,
    },
    /// PROTOENT。
    Protocol {
        /// p_name。
        name: Vec<u8>,
        /// p_aliases。
        aliases: Vec<Vec<u8>>,
        /// p_proto。
        number: u16,
    },
}

/// 構造体の欄。
enum Field<'a> {
    /// 文字列への番地。
    Text(&'a [u8]),
    /// 別名の列への番地。
    Aliases,
    /// 住所の列への番地。
    Addresses,
    /// 16 ビットの値。
    Short(u16),
}

impl Record {
    /// 構造体の欄と、別名と、住所。
    fn parts(&self, width: Word) -> (Vec<Field<'_>>, &[Vec<u8>], &[Vec<u8>]) {
        match self {
            Record::Host { name, aliases, family, addresses } => {
                let length = addresses.first().and_then(|address| u16::try_from(address.len()).ok()).absent(Absent::NotFound, 0);
                (vec![Field::Text(name), Field::Aliases, Field::Short(*family), Field::Short(length), Field::Addresses], aliases, addresses)
            }
            Record::Service { name, aliases, port, protocol } => {
                let port = Field::Short(port.to_be());
                // x64 の SERVENT は s_proto と s_port の順が逆。
                let fields = match width {
                    Word::Narrow => vec![Field::Text(name), Field::Aliases, port, Field::Text(protocol)],
                    Word::Wide => vec![Field::Text(name), Field::Aliases, Field::Text(protocol), port],
                };
                (fields, aliases, &[])
            }
            Record::Protocol { name, aliases, number } => (vec![Field::Text(name), Field::Aliases, Field::Short(*number)], aliases, &[]),
        }
    }
}

/// `at` に置く並び。番地の欄は幅 `width`。32 ビットの番地に収まらなければ `None`。
///
/// # 契約
/// - 後: 番地をたどると、元の答えが読める @test(sake-net-core netdb::tests::the_block_reads_back)
#[must_use]
pub fn encoded(record: &Record, at: u32, width: Word) -> Option<Vec<u8>> {
    let size = usize::try_from(width.size()).ok()?;
    let (fields, aliases, addresses) = record.parts(width);
    // 欄の位置: 番地は番地の幅に、16 ビットの値は 2 に揃える。
    let mut places = Vec::new();
    let mut end = 0usize;
    for field in &fields {
        let unit = match field {
            Field::Short(_) => 2,
            Field::Text(_) | Field::Aliases | Field::Addresses => size,
        };
        end = end.checked_next_multiple_of(unit)?;
        places.push(end);
        end = end.checked_add(unit)?;
    }
    let header = end.checked_next_multiple_of(size)?;
    let alias_list = header;
    let address_list = alias_list.checked_add(aliases.len().checked_add(1)?.checked_mul(size)?)?;
    let address_slots = if matches!(record, Record::Host { .. }) { addresses.len().checked_add(1)? } else { 0 };
    let mut tail_at = address_list.checked_add(address_slots.checked_mul(size)?)?;
    let pointer = |offset: usize| -> Option<Vec<u8>> {
        let address = at.checked_add(u32::try_from(offset).ok()?)?;
        Some(match width {
            Word::Narrow => address.to_le_bytes().to_vec(),
            Word::Wide => u64::from(address).to_le_bytes().to_vec(),
        })
    };
    let mut tail = Vec::new();
    // `bytes` を後ろに置き、その番地を返す。
    let mut place = |bytes: &[u8], terminated: bool| -> Option<Vec<u8>> {
        let here = pointer(tail_at)?;
        tail.extend_from_slice(bytes);
        if terminated {
            tail.push(0);
        }
        tail_at = tail_at.checked_add(bytes.len())?.checked_add(usize::from(terminated))?;
        Some(here)
    };
    let mut block = Vec::new();
    for (field, offset) in fields.iter().zip(places) {
        block.resize(offset, 0);
        match field {
            Field::Text(text) => block.extend(place(text, true)?),
            Field::Aliases => block.extend(pointer(alias_list)?),
            Field::Addresses => block.extend(pointer(address_list)?),
            Field::Short(value) => block.extend_from_slice(&value.to_le_bytes()),
        }
    }
    block.resize(header, 0);
    let mut address_pointers = Vec::new();
    for address in addresses {
        address_pointers.extend(place(address, false)?);
    }
    for alias in aliases {
        block.extend(place(alias, true)?);
    }
    block.resize(address_list, 0);
    if address_slots != 0 {
        block.extend(address_pointers);
        block.resize(address_list.checked_add(address_slots.checked_mul(size)?)?, 0);
    }
    block.extend(tail);
    Some(block)
}
