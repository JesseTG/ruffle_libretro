//! Works out how large to draw the movie.

use euclid::{Size2D, size2};
use libretro::{Environment, GameGeometry};

use crate::options::{AspectRatio, Resolution};
use crate::util::math::{Pixels, Points};

/// How many pixels wide or high the picture can get.
///
/// The frontend makes room for this much as it loads the game, so the picture can change size at any time.
pub const MAX_SIDE: u32 = 4096;

/// What the frontend says about the display.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Display {
    /// Nothing, as it doesn't know the question.
    #[default]
    Unsupported,
    /// That it can't tell, at least for now.
    Unknown,
    Known(Size2D<u32, Pixels>),
}

impl Display {
    pub fn ask(env: &mut Environment<'_>) -> Self {
        let Some(metadata) = env.display_metadata() else {
            return Self::Unsupported;
        };

        match (metadata.geometry.native_width, metadata.geometry.native_height) {
            (Some(width), Some(height)) => Self::Known(size2(width, height)),
            _ => Self::Unknown,
        }
    }

    fn size(self) -> Option<Size2D<f64, Pixels>> {
        match self {
            Self::Known(size) => Some(size.to_f64()),
            Self::Unknown | Self::Unsupported => None,
        }
    }
}

/// The area that the movie plays in, which may be larger than its stage.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Viewport {
    /// The size that doesn't depend on the resolution.
    pub points: Size2D<u32, Points>,
    /// The size of the picture.
    pub pixels: Size2D<u32, Pixels>,
    /// Width by height, before the sizes were rounded.
    aspect_ratio: f64,
}

impl Viewport {
    /// Fits the viewport around a movie, and its picture in the display if that's what the options ask for.
    ///
    /// `max_side` is how many pixels wide or high the GPU can draw.
    pub fn fit(
        movie: Size2D<u32, Points>,
        display: Display,
        resolution: Resolution,
        aspect_ratio: AspectRatio,
        max_side: u32,
    ) -> Self {
        let movie = movie.max(Size2D::splat(1)).to_f64();
        let display = display.size();
        let aspect_ratio = match (aspect_ratio, display) {
            (AspectRatio::Fixed(width, height), _) => f64::from(width) / f64::from(height),
            (AspectRatio::Display, Some(display)) => display.width / display.height,
            (AspectRatio::Display, None) | (AspectRatio::Movie, _) => movie.width / movie.height,
        };

        let points = fit_around(movie, aspect_ratio).round();
        let pixels = match (resolution, display) {
            (Resolution::Display, Some(display)) => fit_inside(display, aspect_ratio),
            (Resolution::Display, None) => points.cast_unit(),
            (Resolution::Times(scale), _) => points.cast_unit() * f64::from(scale),
        };
        // Both have the same shape, so this is the smaller one.
        let pixels = pixels.min(largest(max_side.min(MAX_SIDE), aspect_ratio));

        Self {
            points: points.to_u32().max(Size2D::splat(1)),
            pixels: pixels.round().to_u32().max(Size2D::splat(1)),
            aspect_ratio,
        }
    }

    /// How many of the picture's pixels there are to a point.
    ///
    /// Ruffle needs this too, or a movie that doesn't scale would shrink as the resolution grows.
    pub fn scale(&self) -> f64 {
        // Rounding matters the least on the longer side.
        let pixels = self.pixels.width.max(self.pixels.height);
        let points = self.points.width.max(self.points.height);
        f64::from(pixels) / f64::from(points)
    }

    /// What to tell the frontend. It doesn't depend on the resolution.
    pub fn geometry(&self) -> GameGeometry {
        let base = self.points.to_f64().min(largest(MAX_SIDE, self.aspect_ratio));

        GameGeometry {
            base_width: base.width.round() as u32,
            base_height: base.height.round() as u32,
            max_width: MAX_SIDE,
            max_height: MAX_SIDE,
            aspect_ratio: self.aspect_ratio as f32,
        }
    }
}

/// The smallest size of this shape that holds `content`.
fn fit_around<U>(content: Size2D<f64, U>, aspect_ratio: f64) -> Size2D<f64, U> {
    size2(
        content.width.max(content.height * aspect_ratio),
        content.height.max(content.width / aspect_ratio),
    )
}

/// The largest size of this shape that fits in `bounds`.
fn fit_inside<U>(bounds: Size2D<f64, U>, aspect_ratio: f64) -> Size2D<f64, U> {
    size2(
        bounds.width.min(bounds.height * aspect_ratio),
        bounds.height.min(bounds.width / aspect_ratio),
    )
}

/// The largest size of this shape without a side over `max_side`.
fn largest<U>(max_side: u32, aspect_ratio: f64) -> Size2D<f64, U> {
    fit_inside(Size2D::splat(f64::from(max_side)), aspect_ratio)
}

#[cfg(test)]
mod tests {
    use AspectRatio::{Fixed, Movie};
    use Resolution::Times;

    use super::*;

    const HD: Display = Display::Known(Size2D::new(1920, 1080));

    /// Returns a viewport's points, pixels, and the geometry's base size.
    fn sizes(
        movie: (u32, u32),
        display: Display,
        resolution: Resolution,
        aspect_ratio: AspectRatio,
    ) -> [(u32, u32); 3] {
        let viewport = Viewport::fit(movie.into(), display, resolution, aspect_ratio, MAX_SIDE);
        let geometry = viewport.geometry();
        [
            viewport.points.to_tuple(),
            viewport.pixels.to_tuple(),
            (geometry.base_width, geometry.base_height),
        ]
    }

    #[test]
    fn scales_the_movies_own_size() {
        for scale in 1..=7 {
            assert_eq!(
                sizes((550, 400), HD, Times(scale), Movie),
                [(550, 400), (550 * scale, 400 * scale), (550, 400)]
            );
        }
    }

    #[test]
    fn matches_the_display() {
        let matched = |movie, width, height| {
            let display = Display::Known(size2(width, height));
            sizes(movie, display, Resolution::Display, Movie)[1]
        };

        assert_eq!(matched((550, 400), 1920, 1080), (1485, 1080));
        assert_eq!(matched((550, 400), 3840, 2160), (2970, 2160));
        assert_eq!(matched((550, 400), 1080, 1920), (1080, 785));
        assert_eq!(matched((1920, 1080), 1280, 720), (1280, 720));
        assert_eq!(matched((550, 400), 7680, 4320), (4096, 2979));
    }

    #[test]
    fn keeps_the_movies_size_without_a_display() {
        for display in [Display::Unknown, Display::Unsupported] {
            assert_eq!(
                sizes((550, 400), display, Resolution::Display, AspectRatio::Display),
                [(550, 400); 3]
            );
        }
    }

    #[test]
    fn holds_the_movie_in_another_shape() {
        let wide = (711, 400);
        assert_eq!(sizes((550, 400), HD, Times(1), Fixed(16, 9)), [wide; 3]);
        assert_eq!(sizes((550, 400), HD, Times(2), Fixed(16, 9)), [wide, (1422, 800), wide]);
        assert_eq!(
            sizes((550, 400), HD, Resolution::Display, Fixed(16, 9)),
            [wide, (1920, 1080), wide]
        );
        assert_eq!(sizes((800, 300), HD, Times(1), Fixed(4, 3)), [(800, 600); 3]);
    }

    #[test]
    fn takes_the_displays_shape() {
        let ultrawide = Display::Known(size2(3440, 1440));
        assert_eq!(
            sizes((550, 400), ultrawide, Resolution::Display, AspectRatio::Display),
            [(956, 400), (3440, 1440), (956, 400)]
        );
    }

    #[test]
    fn stays_within_the_limits() {
        assert_eq!(sizes((550, 400), HD, Times(8), Movie)[1], (4096, 2979));
        // The base size can't be larger than the maximum either.
        assert_eq!(
            sizes((5000, 2500), HD, Times(1), Movie),
            [(5000, 2500), (4096, 2048), (4096, 2048)]
        );

        let old_gpu = Viewport::fit(size2(550, 400), HD, Times(4), Movie, 2048);
        assert_eq!(old_gpu.pixels, size2(2048, 1489));
    }

    #[test]
    fn copes_with_an_empty_movie() {
        assert_eq!(sizes((0, 0), HD, Times(1), Movie), [(1, 1); 3]);
    }

    #[test]
    fn tells_the_frontend_the_exact_shape() {
        let viewport = Viewport::fit(size2(550, 400), HD, Times(1), Fixed(16, 9), MAX_SIDE);
        assert_eq!(viewport.geometry().aspect_ratio, 16.0 / 9.0);
    }
}
