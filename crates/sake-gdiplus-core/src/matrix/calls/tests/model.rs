//! 行列の関数の列と、それを当てるモデル。モデルは行列の並び・渡した数・メモリだけを持ち、引数の確かめをその場に書き下す。

use crate::testing::{BASE, Mapped, PLACES, fault};
use super::*;
use crate::cases::GdiplusCase;
use crate::objects::{MOST_POINTS, whole};

mod calls;

pub(super) use calls::{Call, call};

pub(super) struct Model {
    running: bool,
    made: u32,
    pub(super) matrices: BTreeMap<u32, Matrix>,
    pub(super) memory: Mapped,
}

/// ポインタの選び方。
#[derive(Clone, Copy, Debug)]
pub(super) enum Which {
    Null,
    /// 生きている物の何番目か。無ければ渡していないポインタ。
    Live(usize),
    Unknown,
}

/// ゲストの番地の選び方。
#[derive(Clone, Copy, Debug)]
pub(super) enum Place {
    Null,
    At(usize),
    Outside,
}

pub(super) fn which() -> impl Strategy<Value = Which> {
    prop_oneof![1 => Just(Which::Null), 8 => (0_usize..4).prop_map(Which::Live), 1 => Just(Which::Unknown)]
}

pub(super) fn place() -> impl Strategy<Value = Place> {
    prop_oneof![1 => Just(Place::Null), 8 => (0..PLACES / 4).prop_map(Place::At), 1 => Just(Place::Outside)]
}

impl Place {
    pub(super) fn va(self) -> Va {
        Va::new(match self {
            Place::Null => 0,
            Place::At(word) => BASE.saturating_add(u32::try_from(word.saturating_mul(4)).unwrap_or(0)),
            Place::Outside => 0x9000,
        })
    }
}

fn status(status: Status) -> Result<Answer, Halt> {
    Ok(Answer::new(status.code()))
}

impl Model {
    pub(super) fn new(running: bool, memory: Mapped) -> Self {
        Self { running, made: 0, matrices: BTreeMap::new(), memory }
    }

    pub(super) fn handle(&self, which: Which) -> GpMatrix {
        GpMatrix(match which {
            Which::Null => 0,
            Which::Live(at) => self.matrices.keys().nth(at).copied().unwrap_or(4),
            Which::Unknown => 4,
        })
    }

    /// `handle` の行列。NULL か渡していないポインタなら、方法の答え。
    fn find(&self, handle: GpMatrix) -> Result<Matrix, Result<Answer, Halt>> {
        if handle.0 == 0 {
            return Err(status(Status::InvalidParameter));
        }
        self.matrices.get(&handle.0).copied().ok_or(Err(Halt::Refused(GdiplusCase::UnknownObject.into())))
    }

    fn put(&mut self, at: Va, bytes: &[u8]) -> Result<(), Halt> {
        self.memory.put(at.get(), bytes).ok_or_else(fault)
    }

    fn reals<const N: usize>(&self, at: Va) -> Result<[u32; N], Halt> {
        let mut found = [0; N];
        for (index, word) in found.iter_mut().enumerate() {
            let step = u32::try_from(index.saturating_mul(4)).unwrap_or(0);
            *word = self.memory.read(at.get().wrapping_add(step)).ok_or_else(fault)?;
        }
        Ok(found)
    }

    fn hand(&mut self, matrix: Matrix, out: Va) -> Result<Answer, Halt> {
        // 番号の付け方は `sake-gdiplus-rules` の証明が確かめる。
        let handle = sake_gdiplus_rules::numbering::next_handle(self.made).ok_or(Halt::Refused(GdiplusCase::ObjectsRunOut.into()))?;
        let made = self.made.saturating_add(1);
        self.put(out, &handle.to_le_bytes())?;
        self.made = made;
        self.matrices.insert(handle, matrix);
        status(Status::Ok)
    }

    fn create(&mut self, elements: Matrix, out: Va) -> Result<Answer, Halt> {
        match (self.running, out.get()) {
            (false, _) => status(Status::NotInitialized),
            (true, 0) => status(Status::InvalidParameter),
            (true, _) => self.hand(elements, out),
        }
    }

    fn onto(&mut self, [rect, places, out]: [Va; 3], real: fn(u32) -> Real) -> Result<Answer, Halt> {
        if !self.running {
            return status(Status::NotInitialized);
        }
        if [rect, places, out].iter().any(|at| at.get() == 0) {
            return status(Status::InvalidParameter);
        }
        let rect = self.reals::<4>(rect)?.map(real);
        let [a, b, c, d, e, f] = self.reals::<6>(places)?.map(real);
        if let Some(matrix) = Matrix::onto(rect, [Point { x: a, y: b }, Point { x: c, y: d }, Point { x: e, y: f }]) {
            self.hand(matrix, out)
        } else {
            self.put(out, &[0; 4])?;
            status(Status::OutOfMemory)
        }
    }

    fn tell(&mut self, handle: GpMatrix, out: Va, ask: impl FnOnce(&Matrix) -> bool) -> Result<Answer, Halt> {
        if handle.0 == 0 || out.get() == 0 {
            return status(Status::InvalidParameter);
        }
        let matrix = match self.find(handle) {
            Ok(matrix) => matrix,
            Err(answer) => return answer,
        };
        self.put(out, &u32::from(ask(&matrix)).to_le_bytes())?;
        status(Status::Ok)
    }

    fn set(&mut self, handle: GpMatrix, matrix: Matrix) -> Result<Answer, Halt> {
        match self.find(handle) {
            Ok(_) => {
                self.matrices.insert(handle.0, matrix);
                status(Status::Ok)
            }
            Err(answer) => answer,
        }
    }

    fn change(&mut self, handle: GpMatrix, order: u32, change: impl FnOnce(&Matrix, Order) -> Matrix) -> Result<Answer, Halt> {
        let matrix = match self.find(handle) {
            Ok(matrix) => matrix,
            Err(answer) => return answer,
        };
        match Order::of(order) {
            Some(order) => self.set(handle, change(&matrix, order)),
            None => status(Status::InvalidParameter),
        }
    }

    fn points(&mut self, handle: GpMatrix, points: Va, count: i32, map: fn(&Matrix, Point) -> Point) -> Result<Answer, Halt> {
        let matrix = match self.find(handle) {
            Ok(matrix) => matrix,
            Err(answer) => return answer,
        };
        if points.get() == 0 || count <= 0 {
            return status(Status::InvalidParameter);
        }
        if matrix.is_identity() {
            return status(Status::Ok);
        }
        for index in 0..count.cast_unsigned() {
            let at = points.wrapping_add(index.wrapping_mul(8));
            let [x, y] = self.reals::<2>(at)?;
            let moved = map(&matrix, Point { x: Real::from_bits(x), y: Real::from_bits(y) });
            self.put(at, &moved.x.bits().to_le_bytes())?;
            self.put(at.wrapping_add(4), &moved.y.bits().to_le_bytes())?;
        }
        status(Status::Ok)
    }

    fn whole_points(&mut self, handle: GpMatrix, points: Va, count: usize, map: fn(&Matrix, Point) -> Point) -> Result<Answer, Halt> {
        if count > MOST_POINTS {
            return Err(Halt::Refused(GdiplusCase::ManyPoints.into()));
        }
        let mut read = Vec::new();
        for index in 0..count {
            let step = u32::try_from(index.saturating_mul(8)).unwrap_or(0);
            let [x, y] = self.reals::<2>(points.wrapping_add(step))?;
            read.push(Point { x: whole(x), y: whole(y) });
        }
        let matrix = match self.find(handle) {
            Ok(matrix) => matrix,
            Err(answer) => return answer,
        };
        if count == 0 {
            return status(Status::InvalidParameter);
        }
        for (index, point) in read.iter().enumerate() {
            let at = points.wrapping_add(u32::try_from(index.saturating_mul(8)).unwrap_or(0));
            let moved = map(&matrix, *point);
            self.put(at, &moved.x.to_int().to_le_bytes())?;
            self.put(at.wrapping_add(4), &moved.y.to_int().to_le_bytes())?;
        }
        status(Status::Ok)
    }
}
