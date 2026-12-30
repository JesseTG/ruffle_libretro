//! The mouse cursors, which the core draws itself.

use std::io;

use egui::{Color32, ColorImage, Context, Id, LayerId, Order, Rect, TextureHandle, TextureOptions, Vec2, pos2};
use ruffle_core::backend::ui::MouseCursor;

// From the "Original Classic Win2000/XP Cursor Set"
const ARROW: &[u8] = include_bytes!("cursor/arrow.cur");
const HAND: &[u8] = include_bytes!("cursor/hand.cur");
const IBEAM: &[u8] = include_bytes!("cursor/ibeam.cur");
/// The set has no open hand. Ruffle's desktop app shows this one for [`MouseCursor::Grab`] on Windows.
const SIZE_ALL: &[u8] = include_bytes!("cursor/size_all.cur");

const BLACK: [u8; 4] = [0, 0, 0, 255];
const WHITE: [u8; 4] = [255, 255, 255, 255];

struct Cursor {
    texture: TextureHandle,
    /// The pixel of the image that goes on the pointer's position.
    hotspot: Vec2,
}

/// An image per [`MouseCursor`], loaded into egui.
pub struct Cursors {
    arrow: Cursor,
    hand: Cursor,
    ibeam: Cursor,
    grab: Cursor,
}

impl Cursors {
    pub fn load(ctx: &Context) -> Self {
        let load = |name: &str, file: &[u8]| {
            let (image, hotspot) = decode(file).expect("The embedded cursors should be valid");
            let texture = ctx.load_texture(name, image, TextureOptions::NEAREST);
            Cursor { texture, hotspot }
        };

        Self {
            arrow: load("arrow", ARROW),
            hand: load("hand", HAND),
            ibeam: load("ibeam", IBEAM),
            grab: load("grab", SIZE_ALL),
        }
    }

    /// Draws `cursor` over everything else, once egui knows where the pointer is.
    pub fn paint(&self, ctx: &Context, cursor: MouseCursor) {
        let Some(position) = ctx.pointer_latest_pos() else {
            return;
        };
        // The mouse can go one pixel past the stage's far edges, where none of the cursor would show.
        let position = position.min(ctx.viewport_rect().max - Vec2::splat(1.0));

        let Cursor { texture, hotspot } = match cursor {
            MouseCursor::Arrow => &self.arrow,
            MouseCursor::Hand => &self.hand,
            MouseCursor::IBeam => &self.ibeam,
            MouseCursor::Grab => &self.grab,
        };
        let rect = Rect::from_min_size(position - *hotspot, texture.resolution_vec2());
        let whole_texture = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));

        ctx.layer_painter(LayerId::new(Order::TOP, Id::unique("cursor"))).image(
            texture.id(),
            rect,
            whole_texture,
            Color32::WHITE,
        );
    }
}

/// Reads the first image of a `.cur` file, and its hotspot.
fn decode(file: &[u8]) -> io::Result<(ColorImage, Vec2)> {
    let invalid = |reason| io::Error::new(io::ErrorKind::InvalidData, reason);

    let directory = ico::IconDir::read(io::Cursor::new(file))?;
    let entry = directory.entries().first().ok_or_else(|| invalid("No images"))?;
    let (x, y) = entry.cursor_hotspot().ok_or_else(|| invalid("No hotspot"))?;
    let image = entry.decode()?;
    let size = [image.width() as usize, image.height() as usize];
    let mut pixels = image.rgba_data().to_vec();
    outline_inverting_pixels(&mut pixels, size);

    Ok((
        ColorImage::from_rgba_unmultiplied(size, &pixels),
        Vec2::new(x.into(), y.into()),
    ))
}

/// Makes the pixels that would invert the screen black, with a white outline.
///
/// A cursor's mask can leave a pixel transparent and still give it a color, which Windows XORs with the screen.
/// Its I-beam consists of such pixels. `ico` decodes them as that color without alpha,
/// and the pixels that leave the screen alone as black without alpha.
// TODO: Invert the screen for real. egui-wgpu's one blend mode can't,
// so that takes an `egui_wgpu::Callback` with a blend state of its own.
fn outline_inverting_pixels(pixels: &mut [u8], [width, height]: [usize; 2]) {
    let (pixels, _) = pixels.as_chunks_mut::<4>();
    let inverts: Vec<bool> = pixels
        .iter()
        .map(|&[red, green, blue, alpha]| alpha == 0 && [red, green, blue] != [0, 0, 0])
        .collect();
    let touches_inverting = |x: usize, y: usize| {
        let (columns, rows) = (
            x.saturating_sub(1)..(x + 2).min(width),
            y.saturating_sub(1)..(y + 2).min(height),
        );
        rows.flat_map(|y| columns.clone().map(move |x| y * width + x))
            .any(|neighbour| inverts[neighbour])
    };

    for (index, pixel) in pixels.iter_mut().enumerate() {
        if inverts[index] {
            *pixel = BLACK;
        } else if pixel[3] == 0 && touches_inverting(index % width, index / width) {
            *pixel = WHITE;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_reads_the_embedded_cursors_and_their_hotspots() {
        for file in [ARROW, HAND, IBEAM, SIZE_ALL] {
            decode(file).unwrap();
        }
    }
}
