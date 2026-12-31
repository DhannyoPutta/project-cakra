//! How a number lies in a file, and the fast ways through many of them.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Number {
    pub kind: Kind,
    /// Its largest part comes first.
    pub is_big: bool,
}

/// A whole number, one without a sign, or one with a point, and how many bits it has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    I8,
    I16,
    I24,
    I32,
    I64,
    U8,
    U16,
    U32,
    U64,
    F16,
    F32,
    F64,
}

/// Calls a function for the kind of a number: with the bytes of one, what they mean, and the
/// highest and lowest there is.
macro_rules! by_kind {
    ($number:expr, $go:ident($($more:expr),*)) => {
        match ($number.kind, $number.is_big) {
            (Kind::I8, _) => $go($($more,)* i8::from_le_bytes, (i8::MAX, i8::MIN)),
            (Kind::U8, _) => $go($($more,)* u8::from_le_bytes, (u8::MAX, u8::MIN)),
            (Kind::I16, false) => $go($($more,)* i16::from_le_bytes, (i16::MAX, i16::MIN)),
            (Kind::I16, true) => $go($($more,)* i16::from_be_bytes, (i16::MAX, i16::MIN)),
            (Kind::I24, false) => $go($($more,)* i24, (i32::MAX, i32::MIN)),
            (Kind::I24, true) => $go($($more,)* |[a, b, c]| i24([c, b, a]), (i32::MAX, i32::MIN)),
            (Kind::I32, false) => $go($($more,)* i32::from_le_bytes, (i32::MAX, i32::MIN)),
            (Kind::I32, true) => $go($($more,)* i32::from_be_bytes, (i32::MAX, i32::MIN)),
            (Kind::I64, false) => $go($($more,)* i64::from_le_bytes, (i64::MAX, i64::MIN)),
            (Kind::I64, true) => $go($($more,)* i64::from_be_bytes, (i64::MAX, i64::MIN)),
            (Kind::U16, false) => $go($($more,)* u16::from_le_bytes, (u16::MAX, u16::MIN)),
            (Kind::U16, true) => $go($($more,)* u16::from_be_bytes, (u16::MAX, u16::MIN)),
            (Kind::U32, false) => $go($($more,)* u32::from_le_bytes, (u32::MAX, u32::MIN)),
            (Kind::U32, true) => $go($($more,)* u32::from_be_bytes, (u32::MAX, u32::MIN)),
            (Kind::U64, false) => $go($($more,)* u64::from_le_bytes, (u64::MAX, u64::MIN)),
            (Kind::U64, true) => $go($($more,)* u64::from_be_bytes, (u64::MAX, u64::MIN)),
            (Kind::F16, false) => $go($($more,)* f16, (f32::INFINITY, f32::NEG_INFINITY)),
            (Kind::F16, true) => $go($($more,)* |[a, b]| f16([b, a]), (f32::INFINITY, f32::NEG_INFINITY)),
            (Kind::F32, false) => $go($($more,)* f32::from_le_bytes, (f32::INFINITY, f32::NEG_INFINITY)),
            (Kind::F32, true) => $go($($more,)* f32::from_be_bytes, (f32::INFINITY, f32::NEG_INFINITY)),
            (Kind::F64, false) => $go($($more,)* f64::from_le_bytes, (f64::INFINITY, f64::NEG_INFINITY)),
            (Kind::F64, true) => $go($($more,)* f64::from_be_bytes, (f64::INFINITY, f64::NEG_INFINITY)),
        }
    };
}

fn i24([a, b, c]: [u8; 3]) -> i32 {
    i32::from_le_bytes([0, a, b, c]) >> 8
}

fn f16(bytes: [u8; 2]) -> f32 {
    let bits = u16::from_le_bytes(bytes);
    let power = i32::from(bits >> 10 & 31);
    let part = f32::from(bits & 1023) / 1024.0;
    let size = match power {
        0 => part * 2f32.powi(-14),
        31 if part == 0.0 => f32::INFINITY,
        31 => f32::NAN,
        _ => (1.0 + part) * 2f32.powi(power - 15),
    };
    if bits >> 15 == 1 { -size } else { size }
}

/// So that each kind becomes one with 64 bits.
trait Wide {
    fn wide(self) -> f64;
}

macro_rules! wide {
    ($($kind:ty),*) => { $(impl Wide for $kind {
        fn wide(self) -> f64 {
            self as f64
        }
    })* };
}

wide!(i8, i16, i32, i64, u8, u16, u32, u64, f32, f64);

/// The lowest and highest one. What is no number (NaN) does not count.
fn ends<const WIDE: usize, T: Copy + PartialOrd + Wide>(
    bytes: &[u8],
    step: usize,
    of: impl Fn([u8; WIDE]) -> T,
    (mut low, mut high): (T, T),
) -> Option<(f64, f64)> {
    let mut see = |one: &[u8; WIDE]| {
        let one = of(*one);
        // Written like this, the compiler looks at many of them at once.
        low = if one < low { one } else { low };
        high = if one > high { one } else { high };
    };
    match step == WIDE {
        true => bytes.as_chunks().0.iter().for_each(see),
        false => {
            let all = bytes.chunks(step.max(1));
            all.filter_map(<[u8]>::first_chunk).for_each(&mut see);
        }
    }
    (low <= high).then(|| (low.wide(), high.wide()))
}

fn each<const WIDE: usize, T: Wide>(
    bytes: &[u8],
    step: usize,
    tell: &mut dyn FnMut(&[f64]),
    of: impl Fn([u8; WIDE]) -> T,
    _: (T, T),
) {
    // A call for each single one would take longer than the rest.
    let mut some = [0.0; 256];
    let mut many = 0;
    let step = step.max(1);
    for one in bytes.chunks(step).filter_map(<[u8]>::first_chunk) {
        some[many] = of(*one).wide();
        many += 1;
        if many == some.len() {
            tell(&some);
            many = 0;
        }
    }
    tell(&some[..many]);
}

impl Number {
    pub fn small(kind: Kind) -> Self {
        Self {
            kind,
            is_big: false,
        }
    }

    /// How many bytes it has.
    pub fn wide(self) -> usize {
        match self.kind {
            Kind::I8 | Kind::U8 => 1,
            Kind::I16 | Kind::U16 | Kind::F16 => 2,
            Kind::I24 => 3,
            Kind::I32 | Kind::U32 | Kind::F32 => 4,
            Kind::I64 | Kind::U64 | Kind::F64 => 8,
        }
    }

    /// The lowest and highest one in a piece of bytes, if there is any. The next one is always
    /// `step` bytes further.
    pub fn ends(self, bytes: &[u8], step: usize) -> Option<(f64, f64)> {
        by_kind!(self, ends(bytes, step))
    }

    /// Tells all of them, some at a time.
    pub fn each(self, bytes: &[u8], step: usize, tell: &mut dyn FnMut(&[f64])) {
        by_kind!(self, each(bytes, step, tell));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(number: Number, bytes: &[u8], step: usize) -> Vec<f64> {
        let mut all = Vec::new();
        number.each(bytes, step, &mut |some| all.extend(some));
        all
    }

    #[test]
    fn numbers_of_all_kinds_are_read() {
        let small = Number::small;
        assert_eq!(all(small(Kind::I16), &[1, 0, 255, 255], 2), [1.0, -1.0]);
        assert_eq!(
            all(small(Kind::I24), &[0, 0, 128, 255, 255, 127], 3),
            [-8_388_608.0, 8_388_607.0]
        );
        let halves = [0x00, 0x3c, 0x00, 0xc0, 0x01, 0x00, 0x00, 0x7c, 0x55, 0x35];
        assert_eq!(
            all(small(Kind::F16), &halves, 2),
            [1.0, -2.0, 2f64.powi(-24), f64::INFINITY, 0.333_251_953_125]
        );
        for kind in [
            Kind::I8,
            Kind::I16,
            Kind::I24,
            Kind::I32,
            Kind::I64,
            Kind::U8,
            Kind::U16,
            Kind::U32,
            Kind::U64,
        ] {
            let mut bytes = vec![0; small(kind).wide()];
            bytes[0] = 7;
            assert_eq!(all(small(kind), &bytes, bytes.len()), [7.0], "{kind:?}");
            bytes.reverse();
            let big = Number { kind, is_big: true };
            assert_eq!(all(big, &bytes, bytes.len()), [7.0], "{kind:?}");
        }
        let big = Number {
            kind: Kind::F64,
            is_big: true,
        };
        assert_eq!(all(big, &1.5f64.to_be_bytes(), 8), [1.5]);
    }

    #[test]
    fn the_lowest_and_highest_leave_out_what_is_no_number() {
        let number = Number::small(Kind::F32);
        let bytes: Vec<u8> = [f32::NAN, 2.0, -3.0, f32::NAN, 9.0]
            .iter()
            .flat_map(|one| one.to_le_bytes())
            .collect();
        assert_eq!(number.ends(&bytes, 4), Some((-3.0, 9.0)));
        // Every second one.
        assert_eq!(number.ends(&bytes, 8), Some((-3.0, 9.0)));
        assert_eq!(number.ends(&bytes[..4], 4), None);
        assert_eq!(number.ends(&[], 4), None);
        // The end of a piece can be cut inside of a step.
        assert_eq!(
            Number::small(Kind::U8).ends(&[5, 0, 0, 9], 3),
            Some((5.0, 9.0))
        );
    }
}
