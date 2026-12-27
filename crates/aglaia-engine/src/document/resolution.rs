//! Print resolution maps document pixels to a physical length. It never
//! changes raster storage, the brush footprint or the view transform.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Resolution(u32);

impl Resolution {
    pub const DEFAULT: Self = Self(300);
    pub const MAX_PPI: u32 = 2400;

    pub fn new(ppi: u32) -> Result<Self, &'static str> {
        if !(1..=Self::MAX_PPI).contains(&ppi) {
            return Err("Enter a resolution from 1 to 2400 DPI");
        }
        Ok(Self(ppi))
    }

    pub fn parse(text: &str) -> Result<Self, &'static str> {
        Self::new(
            text.trim()
                .parse()
                .map_err(|_| "Enter a resolution in DPI")?,
        )
    }

    pub const fn ppi(self) -> u32 {
        self.0
    }

    pub fn pixels_per_meter(self) -> u32 {
        const INCHES_PER_METER: f64 = 1. / 0.0254;
        (f64::from(self.0) * INCHES_PER_METER).round() as u32
    }

    pub fn print_inches(self, pixels: u32) -> f64 {
        f64::from(pixels) / f64::from(self.0)
    }
}

impl Default for Resolution {
    fn default() -> Self {
        Self::DEFAULT
    }
}
