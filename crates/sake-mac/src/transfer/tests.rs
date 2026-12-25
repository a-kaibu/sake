//! 書き先は、場合の全てを表で確かめる。

use sake_core::host::Stream;
use sake_files::Whence;

use super::{Sink, Unwritable, sink, whence};
use crate::calls::{ERROR, INPUT, OUTPUT};

#[test]
fn every_write_goes_where_the_table_says() {
    for offset in [None, Some(0), Some(7)] {
        for writes in [false, true] {
            for short in [false, true] {
                let file = sink(None, offset, writes, short);
                let cut = writes && short && offset.is_none();
                let there = offset.map_or(Sink::Here, Sink::At);
                assert_eq!(file, if cut { Err(Unwritable::Unmeasured) } else { Ok(there) }, "{offset:?} {writes} {short}");
                for (outside, stream) in [(INPUT, Stream::Out), (OUTPUT, Stream::Out), (ERROR, Stream::Err)] {
                    let wanted = match (writes, cut) {
                        (false, _) => Err(Unwritable::BadDescriptor),
                        (true, true) => Err(Unwritable::BadAddress),
                        (true, false) => Ok(Sink::Host(stream)),
                    };
                    assert_eq!(sink(Some(outside), offset, writes, short), wanted, "{outside} {offset:?} {writes} {short}");
                }
            }
        }
    }
}

#[test]
fn only_five_origins_are_known() {
    let known = [Whence::Start, Whence::Current, Whence::End, Whence::Hole, Whence::Data];
    for number in -3..10 {
        let wanted = usize::try_from(number).ok().and_then(|at| known.get(at)).copied();
        assert_eq!(whence(number), wanted, "{number}");
    }
    assert_eq!((whence(i32::MIN), whence(i32::MAX)), (None, None));
}
