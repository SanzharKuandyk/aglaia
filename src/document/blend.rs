//! The same blend choices drive viewport groups, picking and PNG flattening.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Blend {
    #[default]
    Normal = 0,
    Multiply = 1,
    Screen = 2,
}

impl Blend {
    pub fn apply(self, mut src: [u8; 4], dst: [u8; 4]) -> [u8; 4] {
        if self != Self::Normal && dst[3] != 0 {
            let alpha = u32::from(dst[3]);
            for i in 0..3 {
                let (s, d) = (u32::from(src[i]), u32::from(dst[i]));
                let product = (s * d + 127) / 255;
                let mixed = if self == Self::Multiply {
                    product
                } else {
                    s + d - product
                };
                src[i] = ((s * (255 - alpha) + mixed * alpha + 127) / 255) as u8;
            }
        }
        crate::brush::over(src, dst)
    }
}
