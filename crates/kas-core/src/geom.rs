// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License in the LICENSE-APACHE file or at:
//     https://www.apache.org/licenses/LICENSE-2.0

//! Geometry data types
//!
//! [`Coord`], [`Size`] and [`Offset`] are all 2D integer (`i32`) types,
//! representing positions, sizes and scroll deltas respectively.
//!
//! [`Vec2`] is a 2D floating-point (`f32`) type used mainly for screen-space
//! position during rendering.
//!
//! Conversions types mostly use [`Cast`] and [`Conv`]. [`From`] may be used to
//! simply pack/unpack components. To convert from floating-point types to
//! integer types, use [`CastApprox`] or [`CastTo`] to specify the rounding
//! mode.

use crate::cast::*;
use crate::dir::Directional;
use std::cmp::{Ordering, PartialOrd};
use std::convert::Infallible;

mod transform;
mod vector;
pub use transform::{Affine, Linear};
pub use vector::{DVec2, Quad, Vec2, Vec3};

macro_rules! impl_common {
    ($T:ty) => {
        impl $T {
            /// The constant `(0, 0)`
            pub const ZERO: Self = Self(0, 0);

            /// The minimum value
            pub const MIN: Self = Self(i32::MIN, i32::MIN);

            /// The maximum value
            pub const MAX: Self = Self(i32::MAX, i32::MAX);

            /// Return the minimum, componentwise
            #[inline]
            #[must_use = "method does not modify self but returns a new value"]
            pub fn min(self, other: Self) -> Self {
                Self(self.0.min(other.0), self.1.min(other.1))
            }

            /// Return the maximum, componentwise
            #[inline]
            #[must_use = "method does not modify self but returns a new value"]
            pub fn max(self, other: Self) -> Self {
                Self(self.0.max(other.0), self.1.max(other.1))
            }

            /// Restrict a value to the specified interval, componentwise
            #[inline]
            #[must_use = "method does not modify self but returns a new value"]
            pub fn clamp(self, min: Self, max: Self) -> Self {
                debug_assert!(min <= max);
                self.min(max).max(min)
            }

            /// Return the transpose (swap x and y values)
            #[inline]
            #[must_use = "method does not modify self but returns a new value"]
            pub fn transpose(self) -> Self {
                Self(self.1, self.0)
            }

            /// Return the result of component-wise multiplication
            #[inline]
            #[must_use = "method does not modify self but returns a new value"]
            pub fn cwise_mul(self, rhs: Self) -> Self {
                Self(self.0 * rhs.0, self.1 * rhs.1)
            }

            /// Return the result of component-wise division
            #[inline]
            #[must_use = "method does not modify self but returns a new value"]
            pub fn cwise_div(self, rhs: Self) -> Self {
                Self(self.0 / rhs.0, self.1 / rhs.1)
            }

            /// Return the L1 (rectilinear / taxicab) distance
            #[inline]
            pub fn distance_l1(self) -> i32 {
                self.0.abs() + self.1.abs()
            }

            /// Return the L-inf (max) distance
            #[inline]
            pub fn distance_l_inf(self) -> i32 {
                self.0.abs().max(self.1.abs())
            }

            /// Extract one component, based on a direction
            ///
            /// This merely extracts the horizontal or vertical component.
            /// It never negates it, even if the axis is reversed.
            #[inline]
            pub fn extract<D: Directional>(self, dir: D) -> i32 {
                match dir.is_vertical() {
                    false => self.0,
                    true => self.1,
                }
            }

            /// Set one component of self, based on a direction
            ///
            /// This does not negate components when the direction is reversed.
            #[inline]
            pub fn set_component<D: Directional>(&mut self, dir: D, value: i32) {
                match dir.is_vertical() {
                    false => self.0 = value,
                    true => self.1 = value,
                }
            }
        }

        impl PartialOrd for $T {
            fn partial_cmp(&self, rhs: &Self) -> Option<Ordering> {
                if self == rhs {
                    Some(Ordering::Equal)
                } else if self.0 < rhs.0 && self.1 < rhs.1 {
                    Some(Ordering::Less)
                } else if self.0 > rhs.0 && self.1 > rhs.1 {
                    Some(Ordering::Greater)
                } else {
                    None
                }
            }

            #[inline]
            fn lt(&self, rhs: &Self) -> bool {
                self.0 < rhs.0 && self.1 < rhs.1
            }

            #[inline]
            fn le(&self, rhs: &Self) -> bool {
                self.0 <= rhs.0 && self.1 <= rhs.1
            }

            #[inline]
            fn ge(&self, rhs: &Self) -> bool {
                self.0 >= rhs.0 && self.1 >= rhs.1
            }

            #[inline]
            fn gt(&self, rhs: &Self) -> bool {
                self.0 > rhs.0 && self.1 > rhs.1
            }
        }
    };
}

/// A 2D coordinate, also known as a point
///
/// A coordinate (or point) is an absolute position. One cannot add a point to
/// a point. The difference between two points is an [`Offset`].
///
/// `Coord` implements [`PartialOrd`] such that the comparison must be true of
/// all components: for example `a < b == a.0 < b.0 && a.1 < b.1`.
/// If `c == Coord(0, 1)` and `d == Coord(1, 0)` then
/// `c != d && !(c < d) && !(c > d)`. `Coord` does not implement [`Ord`].
#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Coord(pub i32, pub i32);

impl_common!(Coord);

impl Coord {
    /// Construct
    #[inline]
    pub fn new(x: i32, y: i32) -> Self {
        Self(x, y)
    }

    /// Construct, using the same value on all axes
    #[inline]
    pub const fn splat(n: i32) -> Self {
        Self(n, n)
    }
}

impl From<(i32, i32)> for Coord {
    #[inline]
    fn from(v: (i32, i32)) -> Self {
        Self(v.0, v.1)
    }
}

impl std::ops::Sub for Coord {
    type Output = Offset;

    #[inline]
    fn sub(self, other: Self) -> Offset {
        Offset(self.0 - other.0, self.1 - other.1)
    }
}

impl std::ops::Add<Offset> for Coord {
    type Output = Self;

    #[inline]
    fn add(self, other: Offset) -> Self {
        Coord(self.0 + other.0, self.1 + other.1)
    }
}
impl std::ops::AddAssign<Offset> for Coord {
    #[inline]
    fn add_assign(&mut self, rhs: Offset) {
        self.0 += rhs.0;
        self.1 += rhs.1;
    }
}
impl std::ops::Sub<Offset> for Coord {
    type Output = Self;

    #[inline]
    fn sub(self, other: Offset) -> Self {
        Coord(self.0 - other.0, self.1 - other.1)
    }
}
impl std::ops::SubAssign<Offset> for Coord {
    #[inline]
    fn sub_assign(&mut self, rhs: Offset) {
        self.0 -= rhs.0;
        self.1 -= rhs.1;
    }
}

impl std::ops::Add<Size> for Coord {
    type Output = Self;

    #[inline]
    fn add(self, other: Size) -> Self {
        Coord(self.0 + other.0, self.1 + other.1)
    }
}
impl std::ops::AddAssign<Size> for Coord {
    #[inline]
    fn add_assign(&mut self, rhs: Size) {
        self.0 += rhs.0;
        self.1 += rhs.1;
    }
}
impl std::ops::Sub<Size> for Coord {
    type Output = Self;

    #[inline]
    fn sub(self, other: Size) -> Self {
        Coord(self.0 - other.0, self.1 - other.1)
    }
}
impl std::ops::SubAssign<Size> for Coord {
    #[inline]
    fn sub_assign(&mut self, rhs: Size) {
        self.0 -= rhs.0;
        self.1 -= rhs.1;
    }
}

impl<R: Rounding> ConvTo<Coord, R> for kas_text::Vec2 {
    type Error = R::MaximumError;

    #[inline]
    fn try_conv_to(mode: R, pos: Coord) -> Result<Self, Self::Error> {
        pos.try_cast_to(mode)
    }
}

/// A 2D size, also known as an extent
///
/// This is both a size and a relative position. One can add or subtract a size
/// from a [`Coord`]. One can multiply a size by a scalar.
///
/// A `Size` is expected to be non-negative; some methods such as [`Size::new`]
/// and implementations of subtraction will check this, but only in debug mode
/// (similar to overflow checks on integers).
///
/// Subtraction is defined to be saturating subtraction.
///
/// `Size` implements [`PartialOrd`] such that the comparison must be true of
/// all components: for example `a < b == a.0 < b.0 && a.1 < b.1`.
/// If `c == Size(0, 1)` and `d == Size(1, 0)` then
/// `c != d && !(c < d) && !(c > d)`. `Size` does not implement [`Ord`].
///
/// This may be converted to [`Offset`] with `from` / `into`.
#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Size(pub i32, pub i32);

impl_common!(Size);

impl Size {
    /// Construct
    ///
    /// In debug mode, this asserts that components are non-negative.
    #[inline]
    pub fn new(w: i32, h: i32) -> Self {
        debug_assert!(w >= 0 && h >= 0, "Size::new({w}, {h}): negative value");
        Self(w, h)
    }

    /// Construct, using the same value on all axes
    ///
    /// In debug mode, this asserts that components are non-negative.
    #[inline]
    pub fn splat(n: i32) -> Self {
        debug_assert!(n >= 0, "Size::splat({n}): negative value");
        Self(n, n)
    }

    /// Scale to fit within the target size, keeping aspect ratio
    ///
    /// If either dimension of self is 0, this returns None.
    pub fn aspect_scale_to(self, target: Size) -> Option<Size> {
        if self.0 == 0 || self.1 == 0 {
            return None;
        }

        let h = i32::conv((i64::conv(self.1) * i64::conv(target.0)) / i64::conv(self.0));
        if h <= target.1 {
            Some(Size(target.0, h))
        } else {
            let w = i32::conv((i64::conv(self.0) * i64::conv(target.1)) / i64::conv(self.1));
            Some(Size(w, target.1))
        }
    }
}

impl ConvExact<(i32, i32)> for Size {
    type Error = RangeError;

    fn try_conv_exact(v: (i32, i32)) -> Result<Self, RangeError> {
        if v.0 >= 0 && v.1 >= 0 {
            Ok(Size(v.0, v.1))
        } else {
            Err(RangeError)
        }
    }

    #[inline]
    fn conv_exact(v: (i32, i32)) -> Self {
        Self::new(v.0, v.1)
    }
}

impl std::ops::Add for Size {
    type Output = Self;

    #[inline]
    fn add(self, other: Self) -> Self {
        Size(self.0 + other.0, self.1 + other.1)
    }
}
impl std::ops::AddAssign for Size {
    #[inline]
    fn add_assign(&mut self, rhs: Self) {
        self.0 += rhs.0;
        self.1 += rhs.1;
    }
}

/// Subtract a `Size` from a `Size`
///
/// This is saturating subtraction: `Size::ZERO - Size::splat(6) == Size::ZERO`.
impl std::ops::Sub for Size {
    type Output = Self;

    #[inline]
    fn sub(self, rhs: Self) -> Self {
        // This impl should aid vectorisation.
        Size(self.0 - rhs.0, self.1 - rhs.1).max(Size::ZERO)
    }
}
/// Subtract a `Size` from a `Size`
///
/// This is saturating subtraction.
impl std::ops::SubAssign for Size {
    #[inline]
    fn sub_assign(&mut self, rhs: Self) {
        *self = *self - rhs;
    }
}

/// Multiply a `Size` by an integer
///
/// In debug mode this asserts that the result is non-negative.
impl std::ops::Mul<i32> for Size {
    type Output = Self;

    #[inline]
    fn mul(self, x: i32) -> Self {
        debug_assert!(x >= 0);
        Size(self.0 * x, self.1 * x)
    }
}
/// Divide a `Size` by an integer
///
/// In debug mode this asserts that the result is non-negative.
impl std::ops::Div<i32> for Size {
    type Output = Self;

    #[inline]
    fn div(self, x: i32) -> Self {
        debug_assert!(x >= 0);
        Size(self.0 / x, self.1 / x)
    }
}

/// Convert an [`Offset`] into a [`Coord`]
impl ConvExact<Offset> for Coord {
    type Error = Infallible;

    #[inline]
    fn try_conv_exact(v: Offset) -> Result<Self, Infallible> {
        Ok(Self(v.0, v.1))
    }
}

/// Convert an [`Offset`] into a [`Size`]
///
/// In debug mode this asserts that the result is non-negative.
impl ConvExact<Offset> for Size {
    type Error = RangeError;

    #[inline]
    fn try_conv_exact(v: Offset) -> Result<Self, RangeError> {
        if v.0 >= 0 && v.1 >= 0 {
            Ok(Self(v.0, v.1))
        } else {
            Err(RangeError)
        }
    }

    #[inline]
    fn conv_exact(v: Offset) -> Self {
        debug_assert!(
            v.0 >= 0 && v.1 >= 0,
            "ConvExact::conv_exact({v:?}): negative value"
        );
        Self(v.0, v.1)
    }
}

// used for marigns
impl ConvExact<Size> for (u16, u16) {
    type Error = RangeError;

    #[inline]
    fn try_conv_exact(size: Size) -> Result<Self, RangeError> {
        Ok((size.0.try_cast()?, size.1.try_cast()?))
    }

    #[inline]
    fn conv_exact(size: Size) -> Self {
        (size.0.cast(), size.1.cast())
    }
}
impl ConvExact<(u16, u16)> for Size {
    type Error = Infallible;

    #[inline]
    fn try_conv_exact(v: (u16, u16)) -> Result<Self, Infallible> {
        Ok(Self(v.0.try_cast()?, v.1.try_cast()?))
    }
}

impl ConvExact<(u32, u32)> for Size {
    type Error = RangeError;

    #[inline]
    fn try_conv_exact(v: (u32, u32)) -> Result<Self, RangeError> {
        Ok(Self(v.0.try_cast()?, v.1.try_cast()?))
    }
}

impl ConvExact<Size> for (u32, u32) {
    type Error = RangeError;

    #[inline]
    fn try_conv_exact(size: Size) -> Result<Self, Self::Error> {
        Ok((size.0.try_cast()?, size.1.try_cast()?))
    }
}

impl<R: Rounding> ConvTo<Size, R> for kas_text::Vec2
where
    f32: ConvTo<i32, R>,
{
    type Error = <f32 as ConvTo<i32, R>>::Error;

    #[inline]
    fn try_conv_to(mode: R, size: Size) -> Result<Self, Self::Error> {
        let v: Vec2 = size.try_cast_to(mode)?;
        Ok(v.into())
    }
}

/// A `(x, y)` offset, also known as a **vector**
///
/// This is a relative position. It can be added to or subtracted from a
/// [`Coord`], and it can be added to or subtracted from itself. It can be
/// negative. It can be multiplied by a scalar.
///
/// `Offset` implements [`PartialOrd`] such that the comparison must be true of
/// all components: for example `a < b == a.0 < b.0 && a.1 < b.1`.
/// If `c == Offset(0, 1)` and `d == Offset(1, 0)` then
/// `c != d && !(c < d) && !(c > d)`. `Offset` does not implement [`Ord`].
///
/// This may be converted to [`Size`] with `from` / `into`.
#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Offset(pub i32, pub i32);

impl_common!(Offset);

impl Offset {
    /// Construct
    #[inline]
    pub fn new(x: i32, y: i32) -> Self {
        Self(x, y)
    }

    /// Construct, using the same value on all axes
    #[inline]
    pub const fn splat(n: i32) -> Self {
        Self(n, n)
    }
}

impl From<(i32, i32)> for Offset {
    #[inline]
    fn from(v: (i32, i32)) -> Self {
        Self(v.0, v.1)
    }
}

impl std::ops::Neg for Offset {
    type Output = Self;

    #[inline]
    fn neg(self) -> Self {
        Offset(-self.0, -self.1)
    }
}

impl std::ops::Add for Offset {
    type Output = Self;

    #[inline]
    fn add(self, other: Self) -> Self {
        Offset(self.0 + other.0, self.1 + other.1)
    }
}
impl std::ops::AddAssign for Offset {
    #[inline]
    fn add_assign(&mut self, rhs: Self) {
        self.0 += rhs.0;
        self.1 += rhs.1;
    }
}

impl std::ops::Sub for Offset {
    type Output = Self;

    #[inline]
    fn sub(self, other: Self) -> Self {
        Offset(self.0 - other.0, self.1 - other.1)
    }
}
impl std::ops::SubAssign for Offset {
    #[inline]
    fn sub_assign(&mut self, rhs: Self) {
        self.0 -= rhs.0;
        self.1 -= rhs.1;
    }
}

impl std::ops::Mul<i32> for Offset {
    type Output = Self;

    #[inline]
    fn mul(self, x: i32) -> Self {
        Offset(self.0 * x, self.1 * x)
    }
}
impl std::ops::Div<i32> for Offset {
    type Output = Self;

    #[inline]
    fn div(self, x: i32) -> Self {
        Offset(self.0 / x, self.1 / x)
    }
}

impl ConvExact<Coord> for Offset {
    type Error = Infallible;

    #[inline]
    fn try_conv_exact(v: Coord) -> Result<Self, Infallible> {
        Ok(Self(v.0, v.1))
    }
}

impl ConvExact<Size> for Offset {
    type Error = Infallible;

    #[inline]
    fn try_conv_exact(v: Size) -> Result<Self, Infallible> {
        Ok(Self(v.0, v.1))
    }
}

impl<R: Rounding> ConvTo<Offset, R> for kas_text::Vec2
where
    f32: ConvTo<i32, R>,
{
    type Error = <f32 as ConvTo<i32, R>>::Error;

    #[inline]
    fn try_conv_to(mode: R, v: Offset) -> Result<Self, Self::Error> {
        let v: Vec2 = v.try_cast_to(mode)?;
        Ok(v.into())
    }
}

impl_via_from!((i32, i32): Coord, Offset);

/// An axis-aligned rectangular region
///
/// The region is defined by a point `pos` and an extent `size`, allowing easy
/// translations. It is empty unless `size` is positive on both axes.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Rect {
    pub pos: Coord,
    pub size: Size,
}

impl Rect {
    /// The empty rect (all fields zero)
    pub const ZERO: Self = Self::new(Coord::ZERO, Size::ZERO);

    /// Construct from a [`Coord`] and [`Size`]
    #[inline]
    pub const fn new(pos: Coord, size: Size) -> Self {
        Rect { pos, size }
    }

    /// Construct from two coords
    ///
    /// It is expected that `pos <= pos2`.
    #[inline]
    pub fn from_coords(pos: Coord, pos2: Coord) -> Self {
        let size = (pos2 - pos).cast();
        Rect { pos, size }
    }

    /// Get the second point (pos + size)
    #[inline]
    pub fn pos2(&self) -> Coord {
        self.pos + self.size
    }

    /// Check whether `p` is contained within this rect
    #[inline]
    pub fn contains<P: PartialOrd<Coord>>(&self, p: P) -> bool {
        p >= self.pos && p < self.pos2()
    }

    /// Calculate the intersection of two rects
    #[inline]
    pub fn intersection(&self, rhs: &Rect) -> Option<Rect> {
        let (l1, l2) = (self.pos, self.pos2());
        let (r1, r2) = (rhs.pos, rhs.pos2());
        let pos = l1.max(r1);
        let pos2 = l2.min(r2);
        if pos <= pos2 {
            Some(Rect::new(pos, (pos2 - pos).cast()))
        } else {
            None
        }
    }

    /// Shrink self in all directions by the given `n`
    #[inline]
    #[must_use = "method does not modify self but returns a new value"]
    pub fn shrink(&self, n: i32) -> Rect {
        let pos = self.pos + Offset::splat(n);
        let size = self.size - Size::splat(n + n);
        Rect { pos, size }
    }

    /// Expand self in all directions by the given `n`
    ///
    /// In debug mode this asserts that `n` is non-negative.
    #[inline]
    #[must_use = "method does not modify self but returns a new value"]
    pub fn expand(&self, n: i32) -> Rect {
        debug_assert!(n >= 0);
        let pos = self.pos - Offset::splat(n);
        let size = self.size + Size::splat(n + n);
        Rect { pos, size }
    }
}

impl std::ops::Add<Offset> for Rect {
    type Output = Self;

    #[inline]
    fn add(self, offset: Offset) -> Self {
        Rect::new(self.pos + offset, self.size)
    }
}
impl std::ops::AddAssign<Offset> for Rect {
    #[inline]
    fn add_assign(&mut self, offset: Offset) {
        self.pos += offset;
    }
}

impl std::ops::Sub<Offset> for Rect {
    type Output = Self;

    #[inline]
    fn sub(self, offset: Offset) -> Self {
        Rect::new(self.pos - offset, self.size)
    }
}
impl std::ops::SubAssign<Offset> for Rect {
    #[inline]
    fn sub_assign(&mut self, offset: Offset) {
        self.pos -= offset;
    }
}

#[cfg(feature = "accesskit")]
mod accesskit_impls {
    use super::{Coord, Offset, Rect};
    use cast::{ConvExact, ConvTo, ConvertInto, Rounding};

    impl<R: Rounding> ConvTo<accesskit::Point, Approx> for Coord
    where
        i32: ConvTo<f64, R>,
    {
        type Error = <i32 as ConvTo<f64, R>>::Error;

        fn try_conv_to(mode: R, rect: accesskit::Rect) -> Result<Self, Self::Error> {
            Ok(Coord(p.x.try_cast_to(mode)?, p.y.try_cast_to(mode)?))
        }
    }

    impl<R: Rounding> ConvTo<accesskit::Point, Approx> for Offset
    where
        i32: ConvTo<f64, R>,
    {
        type Error = <i32 as ConvTo<f64, R>>::Error;

        fn try_conv_to(mode: R, rect: accesskit::Rect) -> Result<Self, Self::Error> {
            Ok(Offset(p.x.try_cast_to(mode)?, p.y.try_cast_to(mode)?))
        }
    }

    impl ConvExact<Rect> for accesskit::Rect {
        type Error = Infallible;

        fn try_convert(rect: Rect) -> Result<Self, Infallible> {
            let p = rect.pos;
            let p2 = rect.pos2();
            Ok(accesskit::Rect {
                x0: p.0.try_cast()?,
                y0: p.1.try_cast()?,
                x1: p2.0.try_cast()?,
                y1: p2.1.try_cast()?,
            })
        }
    }

    impl<R: Rounding> ConvTo<accesskit::Rect, Approx> for Rect
    where
        i32: ConvTo<f64, R>,
    {
        type Error = <i32 as ConvTo<f64, R>>::Error;

        fn try_conv_to(rect: accesskit::Rect) -> Result<Self, Self::Error> {
            let mode = R::default();
            let pos = Coord(rect.x0.try_convert(mode)?, rect.y0.try_convert(mode)?);
            let p2 = Coord(rect.x1.try_convert(mode)?, rect.y1.try_convert(mode)?);
            let size = (p2 - pos).cast();
            Ok(Rect { pos, size })
        }
    }
}

mod winit_impls {
    use super::{Coord, Offset, Size};
    use cast::{Cast, CastTo, ConvTo, Rounding};
    use winit::dpi::{PhysicalPosition, PhysicalSize};

    impl<R: Rounding, X> ConvTo<PhysicalPosition<X>, R> for Coord
    where
        i32: ConvTo<X, R>,
    {
        type Error = <i32 as ConvTo<X, R>>::Error;

        #[inline]
        fn try_conv_to(mode: R, pos: PhysicalPosition<X>) -> Result<Self, Self::Error> {
            Ok(Coord(pos.x.try_cast_to(mode)?, pos.y.try_cast_to(mode)?))
        }
    }

    impl<R: Rounding, X> ConvTo<PhysicalSize<X>, R> for Size
    where
        i32: ConvTo<X, R>,
    {
        type Error = <i32 as ConvTo<X, R>>::Error;

        #[inline]
        fn try_conv_to(mode: R, size: PhysicalSize<X>) -> Result<Self, Self::Error> {
            Ok(Size(
                size.width.try_cast_to(mode)?,
                size.height.try_cast_to(mode)?,
            ))
        }
    }

    impl Coord {
        /// Convert to [`PhysicalPosition`]
        ///
        /// This implies that the [`Coord`] was calculated using the correct
        /// scale factor. Before the window has been constructed (when the
        /// scale factor is supposedly unknown) this should not be used.
        #[inline]
        pub fn as_physical(self) -> PhysicalPosition<i32> {
            PhysicalPosition::new(self.0, self.1)
        }
    }

    impl Size {
        /// Convert to [`PhysicalSize`]
        ///
        /// This implies that the [`Size`] was calculated using the correct
        /// scale factor. Before the window has been constructed (when the
        /// scale factor is supposedly unknown) this should not be used.
        #[inline]
        pub fn as_physical(self) -> PhysicalSize<u32> {
            let (w, h): (u32, u32) = self.cast();
            PhysicalSize::new(w, h)
        }
    }

    impl Offset {
        /// Convert to [`PhysicalPosition`]
        ///
        /// This implies that the [`Offset`] was calculated using the correct
        /// scale factor. Before the window has been constructed (when the
        /// scale factor is supposedly unknown) this should not be used.
        #[inline]
        pub fn as_physical_position(self) -> PhysicalPosition<i32> {
            PhysicalPosition::new(self.0, self.1)
        }
    }
}
