//! What a mask keeps of an image: the one rule every search and the mask
//! editor's preview read.

use crate::{Bounded, Item, Mask, MaskShape, Percent, Program};

impl Program {
    /// The mask `item` names, when this program has it.
    pub fn mask_of(&self, item: &Item) -> Option<&Mask> {
        self.masks.get(item.mask.key())
    }
}

impl Mask {
    /// The test of whether this mask keeps the pixel at `(x, y)` of a
    /// `width` by `height` image. A pixel is in the shape when its centre
    /// is; the radius is a share of the image's shorter side.
    pub fn keeps(&self, width: usize, height: usize) -> impl Fn(usize, usize) -> bool {
        let (w, h) = (width as f32, height as f32);
        let (center_x, center_y) = (share(self.center_x) * w, share(self.center_y) * h);
        let (half_w, half_h) = (share(self.base) * w / 2.0, share(self.height) * h / 2.0);
        let radius = share(self.radius) * w.min(h);
        let (shape, inverse) = (self.shape, self.inverse);
        move |x, y| {
            let dx = x as f32 + 0.5 - center_x;
            let dy = y as f32 + 0.5 - center_y;
            let inside = match shape {
                MaskShape::Circle => dx * dx + dy * dy < radius * radius,
                MaskShape::Rectangle => dx.abs() < half_w && dy.abs() < half_h,
            };
            inside == inverse
        }
    }
}

/// `value` as a share of one, held within the image.
fn share(value: Percent<i32>) -> f32 {
    Bounded::MASK_PERCENT.clamp(value.0) as f32 / 100.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::EntityName;

    /// What `mask` keeps of a `width` by `height` image, a row per line.
    fn drawn(mask: &Mask, width: usize, height: usize) -> Vec<String> {
        let keeps = mask.keeps(width, height);
        let mark = |x, y| if keeps(x, y) { '#' } else { '.' };
        (0..height)
            .map(|y| (0..width).map(|x| mark(x, y)).collect())
            .collect()
    }

    #[test]
    fn a_mask_leaves_out_its_shape_or_inverse_keeps_only_it() {
        let rectangle = Mask {
            center_x: Percent(25),
            base: Percent(50),
            height: Percent(50),
            ..Mask::default()
        };
        assert_eq!(
            drawn(&rectangle, 8, 4),
            ["########", "....####", "....####", "########"]
        );
        let inverse = Mask {
            inverse: true,
            ..rectangle
        };
        assert_eq!(
            drawn(&inverse, 8, 4),
            ["........", "####....", "####....", "........"]
        );
        // Half of the shorter side: the circle is as tall as the image.
        let circle = Mask {
            shape: MaskShape::Circle,
            radius: Percent(50),
            inverse: true,
            ..Mask::default()
        };
        assert_eq!(
            drawn(&circle, 8, 4),
            ["...##...", "..####..", "..####..", "...##..."]
        );
    }

    #[test]
    fn a_shape_without_size_covers_no_pixel() {
        for shape in [MaskShape::Rectangle, MaskShape::Circle] {
            for (inverse, all) in [(false, "#####"), (true, ".....")] {
                let mask = Mask {
                    shape,
                    inverse,
                    ..Mask::default()
                };
                let mask = Mask {
                    base: Percent(0),
                    height: Percent(0),
                    radius: Percent(0),
                    ..mask
                };
                assert_eq!(drawn(&mask, 5, 5), [all; 5], "{shape:?} {inverse}");
            }
        }
    }

    #[test]
    fn a_percentage_is_held_within_the_image() {
        assert_eq!(share(Percent(150)), 1.0);
        assert_eq!(share(Percent(-5)), 0.0);
        assert_eq!(share(Percent(25)), 0.25);
    }

    #[test]
    fn an_items_mask_is_found_in_its_program() {
        let mut program = Program::default();
        let round = Mask {
            shape: MaskShape::Circle,
            ..Mask::default()
        };
        program
            .masks
            .insert(EntityName::new("Round"), round.clone());
        let item = |mask: &str| Item {
            mask: EntityName::new(mask),
            ..Item::default()
        };
        assert_eq!(program.mask_of(&item("round")), Some(&round));
        assert_eq!(program.mask_of(&item("Gone")), None);
        assert_eq!(program.mask_of(&item("")), None);
    }
}
