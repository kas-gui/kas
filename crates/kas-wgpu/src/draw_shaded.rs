// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License in the LICENSE-APACHE file or at:
//     https://www.apache.org/licenses/LICENSE-2.0

//! Drawing APIs — shaded drawing

use kas::draw::color::Rgba;
use kas::draw::{DrawIface, DrawImpl, DrawSharedImpl, PassId};
use kas::geom::Quad;

/// Extension trait providing shaded drawing for [`DrawIface`]
///
/// All methods draw some feature.
///
/// Methods are parameterised via a pair of normals, `(inner, outer)`, which
/// specify the surface normal direction at inner and outer edges of the feature
/// respectively (with interpolation between these edges). These have values
/// from the closed range `[-1, 1]`, where -1 points towards the inside of the
/// feature, 1 points away from the feature, and 0 is perpendicular to the
/// screen towards the viewer.
#[kas::split_impl(for<'a, DS: DrawSharedImpl> DrawIface<'a, DS> where DS::Draw: DrawShadedImpl)]
pub trait DrawShaded {
    /// Add a shaded square to the draw buffer
    ///
    /// For shading purposes, the mid-point is considered the inner edge.
    fn shaded_square(&mut self, rect: Quad, norm: (f32, f32), col: Rgba) {
        let pass = self.pass();
        self.draw_mut().shaded_square(pass, rect, norm, col);
    }

    /// Add a shaded circle to the draw buffer
    ///
    /// For shading purposes, the mid-point is considered the inner edge.
    fn shaded_circle(&mut self, rect: Quad, norm: (f32, f32), col: Rgba) {
        let pass = self.pass();
        self.draw_mut().shaded_circle(pass, rect, norm, col);
    }

    /// Add a shaded frame with square corners to the draw buffer
    fn shaded_square_frame(
        &mut self,
        outer: Quad,
        inner: Quad,
        norm: (f32, f32),
        outer_col: Rgba,
        inner_col: Rgba,
    ) {
        let pass = self.pass();
        self.draw_mut()
            .shaded_square_frame(pass, outer, inner, norm, outer_col, inner_col);
    }

    /// Add a shaded frame with rounded corners to the draw buffer
    fn shaded_round_frame(&mut self, outer: Quad, inner: Quad, norm: (f32, f32), col: Rgba) {
        let pass = self.pass();
        self.draw_mut()
            .shaded_round_frame(pass, outer, inner, norm, col);
    }
}

/// Extended draw interface for [`DrawIface`] providing shaded drawing
///
/// This trait is an extension over [`DrawImpl`] providing solid shaded shapes.
///
/// Some drawing primitives (the "round" ones) are partially transparent.
/// If the implementation buffers draw commands, it should draw these
/// primitives after solid primitives.
///
/// Methods are parameterised via a pair of normals, `(inner, outer)`. These may
/// have values from the closed range `[-1, 1]`, where -1 points inwards,
/// 0 is perpendicular to the screen towards the viewer, and 1 points outwards.
pub trait DrawShadedImpl: DrawImpl {
    /// Add a shaded square to the draw buffer
    fn shaded_square(&mut self, pass: PassId, rect: Quad, norm: (f32, f32), col: Rgba);

    /// Add a shaded circle to the draw buffer
    fn shaded_circle(&mut self, pass: PassId, rect: Quad, norm: (f32, f32), col: Rgba);

    /// Add a square shaded frame to the draw buffer.
    fn shaded_square_frame(
        &mut self,
        pass: PassId,
        outer: Quad,
        inner: Quad,
        norm: (f32, f32),
        outer_col: Rgba,
        inner_col: Rgba,
    );

    /// Add a rounded shaded frame to the draw buffer.
    fn shaded_round_frame(
        &mut self,
        pass: PassId,
        outer: Quad,
        inner: Quad,
        norm: (f32, f32),
        col: Rgba,
    );
}
