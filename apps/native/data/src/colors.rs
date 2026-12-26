//! Color clips: the source app's `ClipboardColorValue` (hex, rgb(a), hsl(a) and named CSS colors) and the
//! decoding of the archived `NSColor` a color pasteboard type carries.
use objc2::{ClassType, rc::Retained, runtime::AnyObject};
use objc2_app_kit::{NSColor, NSColorSpace};
use objc2_foundation::{NSData, NSKeyedUnarchiver};

#[derive(Clone, Debug, PartialEq)]
pub struct Rgba {
    pub red: f64,
    pub green: f64,
    pub blue: f64,
    pub alpha: f64,
    /// What the card prints: the copied text for parsed colors, the hex value for archived ones.
    pub display: String,
}

fn byte(component: f64) -> u32 {
    (component.clamp(0.0, 1.0) * 255.0).round() as u32
}

fn linear(component: f64) -> f64 {
    if component <= 0.04045 {
        component / 12.92
    } else {
        ((component + 0.055) / 1.055).powf(2.4)
    }
}

impl Rgba {
    fn new(red: f64, green: f64, blue: f64, alpha: f64, display: String) -> Self {
        Rgba {
            red: red.clamp(0.0, 1.0),
            green: green.clamp(0.0, 1.0),
            blue: blue.clamp(0.0, 1.0),
            alpha: alpha.clamp(0.0, 1.0),
            display,
        }
    }

    /// `#RRGGBB`, with the alpha byte appended when the color is not opaque.
    pub fn hex(&self) -> String {
        let mut value = format!(
            "#{:02X}{:02X}{:02X}",
            byte(self.red),
            byte(self.green),
            byte(self.blue)
        );
        if byte(self.alpha) != 255 {
            value.push_str(&format!("{:02X}", byte(self.alpha)));
        }
        value
    }

    /// The same color for the contract: lowercase `#rrggbbaa`.
    pub fn css(&self) -> String {
        format!(
            "#{:02x}{:02x}{:02x}{:02x}",
            byte(self.red),
            byte(self.green),
            byte(self.blue),
            byte(self.alpha)
        )
    }

    /// Black on light swatches, white on dark ones.
    pub fn contrast(&self) -> &'static str {
        let luminance =
            0.2126 * linear(self.red) + 0.7152 * linear(self.green) + 0.0722 * linear(self.blue);
        if luminance > 0.48 {
            "#000000"
        } else {
            "#ffffff"
        }
    }
}

pub fn parse(text: &str) -> Option<Rgba> {
    let value = text.trim();
    if value.is_empty() {
        return None;
    }
    hex(value)
        .or_else(|| rgb(value))
        .or_else(|| hsl(value))
        .or_else(|| named(value))
}

fn hex(value: &str) -> Option<Rgba> {
    let digits = value.strip_prefix('#')?;
    if !matches!(digits.len(), 3 | 4 | 6 | 8) || !digits.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let expanded: String = if digits.len() <= 4 {
        digits.chars().flat_map(|c| [c, c]).collect()
    } else {
        digits.to_string()
    };
    let channel = |i: usize| u8::from_str_radix(&expanded[i * 2..i * 2 + 2], 16).ok();
    let alpha = if expanded.len() == 8 {
        f64::from(channel(3)?) / 255.0
    } else {
        1.0
    };
    Some(Rgba::new(
        f64::from(channel(0)?) / 255.0,
        f64::from(channel(1)?) / 255.0,
        f64::from(channel(2)?) / 255.0,
        alpha,
        value.to_uppercase(),
    ))
}

/// `name(body)` split into the lowercased name and the text between the first `(` and the last `)`.
fn function(value: &str) -> Option<(String, &str)> {
    if !value.ends_with(')') {
        return None;
    }
    let open = value.find('(')?;
    let name = value[..open].trim().to_lowercase();
    Some((name, &value[open + 1..value.len() - 1]))
}

/// The color arguments, and the alpha token when `/ a` or a fourth value gives one.
fn components(body: &str) -> Option<(Vec<String>, Option<String>)> {
    let spaced = body.replace(',', " ").replace('/', " / ");
    let tokens: Vec<&str> = spaced.split_whitespace().collect();
    if let Some(slash) = tokens.iter().position(|t| *t == "/") {
        let values = tokens[..slash].iter().map(|t| t.to_string()).collect();
        let alpha = tokens.get(slash + 1).map(|t| t.to_string());
        return Some((values, alpha));
    }
    if tokens.len() == 4 {
        return Some((
            tokens[..3].iter().map(|t| t.to_string()).collect(),
            Some(tokens[3].to_string()),
        ));
    }
    Some((tokens.iter().map(|t| t.to_string()).collect(), None))
}

fn number(token: &str) -> Option<f64> {
    token.parse::<f64>().ok().filter(|n| n.is_finite())
}

fn percent(token: &str) -> Option<f64> {
    let n = number(token.strip_suffix('%')?)?;
    (0.0..=100.0).contains(&n).then_some(n / 100.0)
}

fn rgb_component(token: &str) -> Option<f64> {
    if token.ends_with('%') {
        return percent(token);
    }
    let n = number(token)?;
    (0.0..=255.0).contains(&n).then_some(n / 255.0)
}

fn alpha_component(token: Option<&str>) -> Option<f64> {
    let Some(token) = token else { return Some(1.0) };
    if token.ends_with('%') {
        return percent(token);
    }
    let n = number(token)?;
    (0.0..=1.0).contains(&n).then_some(n)
}

fn rgb(value: &str) -> Option<Rgba> {
    let (name, body) = function(value)?;
    if !matches!(name.as_str(), "rgb" | "rgba") {
        return None;
    }
    let (values, alpha) = components(body)?;
    if values.len() != 3 {
        return None;
    }
    Some(Rgba::new(
        rgb_component(&values[0])?,
        rgb_component(&values[1])?,
        rgb_component(&values[2])?,
        alpha_component(alpha.as_deref())?,
        value.to_string(),
    ))
}

fn hsl(value: &str) -> Option<Rgba> {
    let (name, body) = function(value)?;
    if !matches!(name.as_str(), "hsl" | "hsla") {
        return None;
    }
    let (values, alpha) = components(body)?;
    if values.len() != 3 {
        return None;
    }
    let hue = number(&values[0].replace("deg", ""))?;
    let saturation = percent(&values[1])?;
    let lightness = percent(&values[2])?;
    let alpha = alpha_component(alpha.as_deref())?;
    let hue = hue.rem_euclid(360.0) / 360.0;
    let chroma = (1.0 - (2.0 * lightness - 1.0).abs()) * saturation;
    let segment = hue * 6.0;
    let secondary = chroma * (1.0 - (segment % 2.0 - 1.0).abs());
    let (r, g, b) = match segment {
        s if s < 1.0 => (chroma, secondary, 0.0),
        s if s < 2.0 => (secondary, chroma, 0.0),
        s if s < 3.0 => (0.0, chroma, secondary),
        s if s < 4.0 => (0.0, secondary, chroma),
        s if s < 5.0 => (secondary, 0.0, chroma),
        _ => (chroma, 0.0, secondary),
    };
    let offset = lightness - chroma / 2.0;
    Some(Rgba::new(
        r + offset,
        g + offset,
        b + offset,
        alpha,
        value.to_string(),
    ))
}

fn named(value: &str) -> Option<Rgba> {
    let (r, g, b, a) = match value.to_lowercase().as_str() {
        "black" => (0.0, 0.0, 0.0, 1.0),
        "white" => (1.0, 1.0, 1.0, 1.0),
        "red" => (1.0, 0.0, 0.0, 1.0),
        "green" => (0.0, 0.502, 0.0, 1.0),
        "blue" => (0.0, 0.0, 1.0, 1.0),
        "yellow" => (1.0, 1.0, 0.0, 1.0),
        "cyan" | "aqua" => (0.0, 1.0, 1.0, 1.0),
        "magenta" | "fuchsia" => (1.0, 0.0, 1.0, 1.0),
        "gray" | "grey" => (0.502, 0.502, 0.502, 1.0),
        "orange" => (1.0, 0.647, 0.0, 1.0),
        "purple" => (0.502, 0.0, 0.502, 1.0),
        "pink" => (1.0, 0.753, 0.796, 1.0),
        "brown" => (0.647, 0.165, 0.165, 1.0),
        "transparent" => (0.0, 0.0, 0.0, 0.0),
        _ => return None,
    };
    Some(Rgba::new(r, g, b, a, value.to_string()))
}

/// The archived `NSColor` of `com.apple.cocoa.pasteboard.color`, converted to sRGB.
pub fn decode(data: &[u8]) -> Option<Rgba> {
    let bytes = NSData::with_bytes(data);
    // SAFETY: The class is NSColor, which supports secure coding; a decode failure is an `Err`.
    let object: Retained<AnyObject> = unsafe {
        NSKeyedUnarchiver::unarchivedObjectOfClass_fromData_error(NSColor::class(), &bytes)
    }
    .ok()?;
    let color = object.downcast::<NSColor>().ok()?;
    let srgb = color.colorUsingColorSpace(&NSColorSpace::sRGBColorSpace())?;
    let mut value = Rgba::new(
        srgb.redComponent(),
        srgb.greenComponent(),
        srgb.blueComponent(),
        srgb.alphaComponent(),
        String::new(),
    );
    value.display = value.hex();
    Some(value)
}
