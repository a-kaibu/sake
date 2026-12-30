//! 根の署名の直列化と読み手の性質。塊は、部品から組み立てたものと比べる。

use proptest::prelude::*;
use sake_winapi::args::{ComObject, DataLength, Revision};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::super::reader::{CreateVersionedRootSignatureDeserializer, get_root_signature_desc, get_root_signature_desc_at_version, get_unconverted_root_signature_desc};
use super::super::signature::{SerializeRootSignature, SerializeVersionedRootSignature};
use super::super::{E_FAIL, E_INVALIDARG, S_OK};
use super::{DESC, IID, OUT, READER, Shell};
use crate::root::desc::{VERSION_LEN, laid};
use crate::root::tests::{accepted, blob, version};
use crate::root::{Version, rts0};

/// 塊を置く場所。
const DATA: u32 = 0x4_0000;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 記述を直列化すると、組み立てた塊と同じ。読めない所があれば止まり、塊は作らない。
    #[test]
    fn a_description_is_written_as_its_container(root in accepted(), version in version(), versioned: bool, silent: bool, hole: bool) {
        let mut shell = Shell::new();
        let laid = laid(&root, if versioned { version } else { Version::V10 }, DESC).ok_or_else(|| TestCaseError::fail("置けない記述"))?;
        shell.place(DESC, &laid);
        if hole {
            shell.memory.remove(&(DESC + 8));
        }
        let errors = Va::new(if silent { 0 } else { OUT + 4 });
        let answer = if versioned {
            shell.writing::<SerializeVersionedRootSignature>((Va::new(DESC), Va::new(OUT), errors))
        } else {
            shell.writing::<SerializeRootSignature>((Va::new(DESC + VERSION_LEN), Revision(1), Va::new(OUT), errors))
        };
        if hole {
            prop_assert!(matches!(answer, Err(Halt::Refused(_))));
            return Ok(());
        }
        let (answer, blobs) = answer.map_err(|halt| TestCaseError::fail(format!("{halt:?}")))?;
        prop_assert_eq!(answer.value == S_OK, shell.word(OUT) != 0 && shell.word(OUT) != 0xCCCC_CCCC);
        if answer.value == S_OK {
            prop_assert_eq!(blobs.first(), Some(&blob(&root, if versioned { version } else { Version::V10 })));
            prop_assert_eq!(shell.out.first(), Some(&shell.word(OUT)));
        } else {
            prop_assert!(answer.value == E_INVALIDARG && (silent || blobs.last().is_some_and(|text| text.last() == Some(&0))));
        }
        prop_assert_eq!(silent, shell.word(OUT + 4) == 0xCCCC_CCCC);
    }

    /// 読み手の渡す三つの版は、塊の記述をその番地に置いたもの。返すとブロックも戻る。
    #[test]
    fn a_reader_holds_the_three_versions(root in accepted(), version in version(), number in 0_u32..5) {
        let container = blob(&root, version);
        let mut shell = Shell::new();
        shell.place(IID, &READER);
        shell.place(DATA, &container);
        let size = DataLength(u32::try_from(container.len())?);
        prop_assert_eq!(shell.making::<CreateVersionedRootSignatureDeserializer>((Va::new(DATA), size, Va::new(IID), Va::new(OUT))), Ok(Answer::new(S_OK)));
        let this = ComObject(shell.word(OUT));
        let (own, read) = rts0::decode(&container, DATA).map_err(|_| TestCaseError::fail("読めない塊"))?;
        let mut places = Vec::new();
        for asked in Version::ALL {
            prop_assert_eq!(get_root_signature_desc_at_version(shell.state(), (this, Revision(asked.number()), Va::new(OUT))), Ok(Answer::new(S_OK)));
            let at = shell.word(OUT);
            let bytes = laid(&read, asked, at).ok_or_else(|| TestCaseError::fail("置けない記述"))?;
            prop_assert_eq!(shell.bytes(at, bytes.len()), bytes);
            places.push((asked, at));
        }
        let place = |wanted: Version| places.iter().find(|(asked, _)| *asked == wanted).map_or(0, |(_, at)| *at);
        prop_assert_eq!(get_unconverted_root_signature_desc(&mut shell.runtime, (this,)), Ok(Answer::new(place(own))));
        prop_assert_eq!(get_root_signature_desc(&mut shell.runtime, (this,)), Ok(Answer::new(place(Version::V10).saturating_add(VERSION_LEN))));
        let unknown = get_root_signature_desc_at_version(shell.state(), (this, Revision(number), Va::new(OUT))).map(|answer| answer.value);
        prop_assert_eq!(unknown, Ok(if Version::of(number).is_some() { S_OK } else { E_FAIL }));
        prop_assert_eq!(shell.release(this.0), Ok(Answer::new(0)));
        prop_assert!(shell.out.is_empty());
    }
}
