//! A colour, and WCAG's measure of how well two of them can be told apart.

/// An opaque sRGB colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Color {
    pub const BLACK: Color = Color::hex(0x000000);
    pub const WHITE: Color = Color::hex(0xffffff);

    /// `0xrrggbb`
    pub const fn hex(rgb: u32) -> Color {
        Color {
            r: (rgb >> 16) as u8,
            g: (rgb >> 8) as u8,
            b: rgb as u8,
        }
    }

    /// Reads `#rrggbb`.
    pub fn parse(text: &str) -> Option<Color> {
        let digits = text.strip_prefix('#').filter(|d| d.len() == 6 && d.bytes().all(|b| b.is_ascii_hexdigit()))?;
        u32::from_str_radix(digits, 16).ok().map(Color::hex)
    }

    /// Reads `#rgb`, `#rgba`, `#rrggbb` or `#rrggbbaa`. The second value is the opacity, from 0 to 1.
    pub fn parse_with_opacity(text: &str) -> Option<(Color, f32)> {
        let digits = text.strip_prefix('#').filter(|d| d.bytes().all(|b| b.is_ascii_hexdigit()))?;
        let digits: String = match digits.len() {
            3 | 4 => digits.chars().flat_map(|c| [c, c]).collect(),
            6 | 8 => digits.into(),
            _ => return None,
        };
        let byte = |ix: usize| u8::from_str_radix(&digits[ix..ix + 2], 16).ok();
        let opacity = if digits.len() == 8 { byte(6)? } else { 255 };
        let color = Color {
            r: byte(0)?,
            g: byte(2)?,
            b: byte(4)?,
        };
        Some((color, opacity as f32 / 255.))
    }

    /// `part` of `other` over this colour, from 0 to 1.
    pub fn mix(self, other: Color, part: f32) -> Color {
        let m = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * part).round() as u8;
        Color {
            r: m(self.r, other.r),
            g: m(self.g, other.g),
            b: m(self.b, other.b),
        }
    }

    /// WCAG's relative luminance, from 0 to 1.
    pub fn luminance(self) -> f32 {
        0.2126 * linear(self.r) + 0.7152 * linear(self.g) + 0.0722 * linear(self.b)
    }

    /// WCAG's contrast ratio, from 1 to 21.
    pub fn contrast(self, other: Color) -> f32 {
        let (a, b) = (self.luminance() + 0.05, other.luminance() + 0.05);
        a.max(b) / a.min(b)
    }

    /// Whether white can be read better on it than black. One of the two always has a contrast of 4.58 or more.
    pub fn is_dark(self) -> bool {
        self.contrast(Color::WHITE) >= self.contrast(Color::BLACK)
    }

    /// Lightness, chroma and hue in OKLCH. The hue is in degrees, from 0 to 360.
    pub fn oklch(self) -> [f32; 3] {
        let [l, a, b] = self.oklab();
        [l, a.hypot(b), b.atan2(a).to_degrees().rem_euclid(360.)]
    }

    /// The colour with this lightness and hue. The chroma is reduced where sRGB doesn't have that much.
    pub fn from_oklch([l, chroma, hue]: [f32; 3]) -> Color {
        let (sin, cos) = hue.to_radians().sin_cos();
        let linear = |chroma: f32| from_oklab([l, chroma * cos, chroma * sin]);
        let fits = |chroma: f32| linear(chroma).iter().all(|v| (-0.0005..=1.0005).contains(v));
        let mut most = chroma;
        if !fits(chroma) {
            let mut least = 0.;
            for _ in 0..20 {
                let middle = (least + most) / 2.;
                if fits(middle) { least = middle } else { most = middle }
            }
            most = least;
        }
        let [r, g, b] = linear(most).map(|v| {
            let v = v.clamp(0., 1.);
            let v = if v <= 0.0031308 { v * 12.92 } else { 1.055 * v.powf(1. / 2.4) - 0.055 };
            (v * 255.).round() as u8
        });
        Color { r, g, b }
    }

    /// How different two colours look: the distance in OKLab, which is ΔE in OKLCH. Below 0.02 it is hard to see.
    pub fn difference(self, other: Color) -> f32 {
        let (a, b) = (self.oklab(), other.oklab());
        (0..3).map(|ix| (a[ix] - b[ix]).powi(2)).sum::<f32>().sqrt()
    }

    /// Björn Ottosson's OKLab.
    fn oklab(self) -> [f32; 3] {
        let [r, g, b] = [self.r, self.g, self.b].map(linear);
        let l = (0.412_221_47 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
        let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
        let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
        [
            0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
            1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
            0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
        ]
    }

    /// Whether it has a hue that one can see. Black, white and greys don't.
    pub fn is_colourful(self) -> bool {
        self.r.max(self.g).max(self.b) - self.r.min(self.g).min(self.b) > 38
    }
}

/// A channel without sRGB's gamma.
fn linear(v: u8) -> f32 {
    let v = v as f32 / 255.;
    if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}

/// Red, green and blue without gamma. Outside 0 to 1 it is a colour that sRGB doesn't have.
fn from_oklab([l, a, b]: [f32; 3]) -> [f32; 3] {
    let x = (l + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
    let y = (l - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
    let z = (l - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
    [
        4.076_741_7 * x - 3.307_711_6 * y + 0.230_969_94 * z,
        -1.268_438 * x + 2.609_757_4 * y - 0.341_319_4 * z,
        -0.004_196_086_3 * x - 0.703_418_6 * y + 1.707_614_7 * z,
    ]
}

impl std::fmt::Display for Color {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }
}
