//! kome の番号と時刻の保存。
//!
//! 番号は、発行した実行インスタンスごと書く。[`kome::Kernel::load`] で読んだ状態は、書いた状態が発行した番号をそのまま受け付ける。

use core::num::NonZeroU32;

use kome::{Deadline, Duration, Id, Instant, InstanceId, Kind, Period};

use crate::shape::{Shape, Shapes};
use crate::{Input, LoadError, Save, Writer, fields, variant};

impl Save for InstanceId {
    fn save(&self, out: &mut Writer) {
        self.get().save(out);
    }

    fn load(input: Input<'_>) -> Result<InstanceId, LoadError> {
        u64::load(input).map(InstanceId::new)
    }

    fn shape(shapes: &Shapes) -> Shape {
        u64::shape(shapes)
    }
}

/// 1 番がスロット、2 番が世代、3 番が発行元。
impl<K: Kind> Save for Id<K> {
    fn save(&self, out: &mut Writer) {
        (self.slot(), self.generation(), self.issuer()).save(out);
    }

    fn load(input: Input<'_>) -> Result<Id<K>, LoadError> {
        let (slot, generation, issuer) = <(u32, NonZeroU32, InstanceId)>::load(input)?;
        Ok(Id::saved(slot, generation, issuer))
    }

    fn shape(shapes: &Shapes) -> Shape {
        <(u32, NonZeroU32, InstanceId)>::shape(shapes)
    }
}

/// ナノ秒の数で書く。
macro_rules! nanos {
    ($($type:ty),* $(,)?) => {$(
        impl Save for $type {
            fn save(&self, out: &mut Writer) {
                self.nanos().save(out);
            }

            fn load(input: Input<'_>) -> Result<$type, LoadError> {
                u64::load(input).map(<$type>::from_nanos)
            }

            fn shape(shapes: &Shapes) -> Shape {
                u64::shape(shapes)
            }
        }
    )*};
}

nanos!(Instant, Duration);

impl Save for Period {
    fn save(&self, out: &mut Writer) {
        self.get().save(out);
    }

    fn load(input: Input<'_>) -> Result<Period, LoadError> {
        Period::new(Duration::load(input)?).ok_or(LoadError::Malformed)
    }

    fn shape(shapes: &Shapes) -> Shape {
        Duration::shape(shapes)
    }
}

/// 期限が無ければ 2 番の種類。
impl Save for Deadline {
    fn save(&self, out: &mut Writer) {
        match self {
            Deadline::At(at) => out.variant(1, |out| out.field(1, at)),
            Deadline::Never => out.variant(2, |_| {}),
        }
    }

    fn load(input: Input<'_>) -> Result<Deadline, LoadError> {
        let (tag, body) = variant(input)?;
        match tag {
            1 => {
                let [at] = fields(body, [1], &[])?;
                Instant::load(at.ok_or(LoadError::Malformed)?).map(Deadline::At)
            }
            2 => <()>::load(body).map(|()| Deadline::Never),
            0 | 3..=u64::MAX => Err(LoadError::Newer),
        }
    }

    fn shape(shapes: &Shapes) -> Shape {
        Shape::kinds([(1, Shape::tuple([Instant::shape(shapes)])), (2, <()>::shape(shapes))])
    }
}
