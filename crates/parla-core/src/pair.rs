//! Two numbers at a time. With the vector instructions of WebAssembly these are vectors; elsewhere the compiler
//! makes them of arrays by itself. The results are the same.
use std::ops::{Add, Div, Mul, Neg, Sub};

#[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
mod imp {
    use std::arch::wasm32::*;

    #[derive(Clone, Copy)]
    pub struct Pair(v128);

    impl Pair {
        pub fn new(a: f64, b: f64) -> Self {
            Pair(f64x2(a, b))
        }
        pub fn first(self) -> f64 {
            f64x2_extract_lane::<0>(self.0)
        }
        pub fn second(self) -> f64 {
            f64x2_extract_lane::<1>(self.0)
        }
        pub fn swapped(self) -> Self {
            Pair(i64x2_shuffle::<1, 0>(self.0, self.0))
        }
        /// With the second number negated: the conjugate, if the two are the parts of a complex number.
        pub fn conj(self) -> Self {
            Pair(v128_xor(self.0, f64x2(0.0, -0.0)))
        }
        pub(super) fn add(self, b: Self) -> Self {
            Pair(f64x2_add(self.0, b.0))
        }
        pub(super) fn sub(self, b: Self) -> Self {
            Pair(f64x2_sub(self.0, b.0))
        }
        pub(super) fn mul(self, b: Self) -> Self {
            Pair(f64x2_mul(self.0, b.0))
        }
        pub(super) fn neg(self) -> Self {
            Pair(f64x2_neg(self.0))
        }
        pub(super) fn div(self, b: Self) -> Self {
            Pair(f64x2_div(self.0, b.0))
        }
        pub fn sqrt(self) -> Self {
            Pair(f64x2_sqrt(self.0))
        }
    }
}

#[cfg(not(all(target_arch = "wasm32", target_feature = "simd128")))]
mod imp {
    #[derive(Clone, Copy)]
    pub struct Pair([f64; 2]);

    impl Pair {
        pub fn new(a: f64, b: f64) -> Self {
            Pair([a, b])
        }
        pub fn first(self) -> f64 {
            self.0[0]
        }
        pub fn second(self) -> f64 {
            self.0[1]
        }
        pub fn swapped(self) -> Self {
            Pair([self.0[1], self.0[0]])
        }
        /// With the second number negated: the conjugate, if the two are the parts of a complex number.
        pub fn conj(self) -> Self {
            Pair([self.0[0], -self.0[1]])
        }
        pub(super) fn add(self, b: Self) -> Self {
            Pair([self.0[0] + b.0[0], self.0[1] + b.0[1]])
        }
        pub(super) fn sub(self, b: Self) -> Self {
            Pair([self.0[0] - b.0[0], self.0[1] - b.0[1]])
        }
        pub(super) fn mul(self, b: Self) -> Self {
            Pair([self.0[0] * b.0[0], self.0[1] * b.0[1]])
        }
        pub(super) fn neg(self) -> Self {
            Pair([-self.0[0], -self.0[1]])
        }
        pub(super) fn div(self, b: Self) -> Self {
            Pair([self.0[0] / b.0[0], self.0[1] / b.0[1]])
        }
        pub fn sqrt(self) -> Self {
            Pair([self.0[0].sqrt(), self.0[1].sqrt()])
        }
    }
}

pub(crate) use imp::Pair;

impl Pair {
    pub fn both(a: f64) -> Self {
        Pair::new(a, a)
    }
}

impl From<[f64; 2]> for Pair {
    fn from([a, b]: [f64; 2]) -> Self {
        Pair::new(a, b)
    }
}

impl From<Pair> for [f64; 2] {
    fn from(pair: Pair) -> Self {
        [pair.first(), pair.second()]
    }
}

impl Default for Pair {
    fn default() -> Self {
        Pair::new(0.0, 0.0)
    }
}

impl Add for Pair {
    type Output = Pair;
    fn add(self, b: Pair) -> Pair {
        self.add(b)
    }
}

impl Sub for Pair {
    type Output = Pair;
    fn sub(self, b: Pair) -> Pair {
        self.sub(b)
    }
}

impl Mul for Pair {
    type Output = Pair;
    fn mul(self, b: Pair) -> Pair {
        self.mul(b)
    }
}

impl Div for Pair {
    type Output = Pair;
    fn div(self, b: Pair) -> Pair {
        self.div(b)
    }
}

impl Mul<f64> for Pair {
    type Output = Pair;
    fn mul(self, b: f64) -> Pair {
        self.mul(Pair::both(b))
    }
}

impl Neg for Pair {
    type Output = Pair;
    fn neg(self) -> Pair {
        self.neg()
    }
}
