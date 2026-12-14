//! Separable morphological mask operations (erosion for gap closure, dilation
//! for ink under-expansion) using one reusable scratch buffer to minimize peak RAM.

/// Reusable horizontal-pass buffer shared across erode and dilate passes.
#[derive(Default)]
pub(super) struct MorphScratch {
    horiz: Vec<u8>,
}

impl MorphScratch {
    /// Erode open (`!= 0`) pixels by `radius` into `dst`.
    /// Pixels outside the grid are treated as open so the frame/lasso perimeter
    /// never creates an artificial barrier.
    pub fn erode_into(&mut self, src: &[u8], dst: &mut Vec<u8>, w: usize, h: usize, radius: usize) {
        let len = w * h;
        dst.clear();
        if radius == 0 || len == 0 {
            dst.extend_from_slice(src);
            return;
        }
        self.horiz.clear();
        self.horiz.resize(len, 0);
        for y in 0..h {
            let row = &src[y * w..(y + 1) * w];
            let out = &mut self.horiz[y * w..(y + 1) * w];
            let mut run = radius;
            for x in 0..w {
                run = if row[x] != 0 { run + 1 } else { 0 };
                if run > radius {
                    out[x] = 1;
                }
            }
            run = radius;
            for x in (0..w).rev() {
                run = if row[x] != 0 { run + 1 } else { 0 };
                if run <= radius {
                    out[x] = 0;
                }
            }
        }
        dst.resize(len, 0);
        for x in 0..w {
            let mut run = radius;
            for y in 0..h {
                run = if self.horiz[y * w + x] != 0 {
                    run + 1
                } else {
                    0
                };
                if run > radius {
                    dst[y * w + x] = 1;
                }
            }
            run = radius;
            for y in (0..h).rev() {
                run = if self.horiz[y * w + x] != 0 {
                    run + 1
                } else {
                    0
                };
                if run <= radius {
                    dst[y * w + x] = 0;
                }
            }
        }
    }

    /// Dilate active (`!= 0`) pixels in `buf` in place by `radius`.
    pub fn dilate_in_place(&mut self, buf: &mut [u8], w: usize, h: usize, radius: usize) {
        let len = w * h;
        if radius == 0 || len == 0 {
            return;
        }
        self.horiz.clear();
        self.horiz.resize(len, 0);
        for y in 0..h {
            let row = &buf[y * w..(y + 1) * w];
            let out = &mut self.horiz[y * w..(y + 1) * w];
            let mut countdown = 0usize;
            for x in 0..w {
                if row[x] != 0 {
                    countdown = radius + 1;
                }
                if countdown > 0 {
                    out[x] = 1;
                    countdown -= 1;
                }
            }
            countdown = 0;
            for x in (0..w).rev() {
                if row[x] != 0 {
                    countdown = radius + 1;
                }
                if countdown > 0 {
                    out[x] = 1;
                    countdown -= 1;
                }
            }
        }
        buf.fill(0);
        for x in 0..w {
            let mut countdown = 0usize;
            for y in 0..h {
                if self.horiz[y * w + x] != 0 {
                    countdown = radius + 1;
                }
                if countdown > 0 {
                    buf[y * w + x] = 1;
                    countdown -= 1;
                }
            }
            countdown = 0;
            for y in (0..h).rev() {
                if self.horiz[y * w + x] != 0 {
                    countdown = radius + 1;
                }
                if countdown > 0 {
                    buf[y * w + x] = 1;
                    countdown -= 1;
                }
            }
        }
    }
}
