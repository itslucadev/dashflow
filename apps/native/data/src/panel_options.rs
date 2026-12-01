//! Typed boundary for Contract's SurfaceOptions record (field order is declared there).
use exact_runner::Value;
#[derive(Clone)]
pub struct PanelOptions {
    pub width: f64,
    pub card_height: f64,
    pub card_width: f64,
    pub padding: f64,
    pub gap: f64,
    pub location: String,
    pub margin: f64,
    pub radius: f64,
    pub columns: f64,
    pub motion: String,
    pub animate: bool,
    pub follow_cursor: bool,
    pub draggable: bool,
    pub scale: f64,
    /// Height of the message banners shown above the cards (Clippy's `messageChromeHeight`).
    pub chrome: f64,
    /// The launcher's dragged position relative to the visible frame; `None` for the default.
    pub position: Option<(f64, f64)>,
    /// The Compact Bar's search capsule width, the part a press can drag.
    pub capsule_width: f64,
    /// The Compact Bar's height, also the Result List header's.
    pub bar_height: f64,
    /// The Compact Bar's width with its Compact Shortcuts out.
    pub bar_width: f64,
    /// A resize of the shown panel: stays on the window's current screen.
    pub resize: bool,
    /// A resize between the Compact Bar and the Result List that glides instead of snapping.
    pub morph: bool,
    /// Whether the Clipboard Panel appears to others while the screen is shared or recorded.
    pub share_visible: bool,
}
impl PanelOptions {
    pub fn read(value: &Value) -> Result<Self, String> {
        let Value::Record(fields) = value else {
            return Err("Expected SurfaceOptions.".into());
        };
        let number = |i: usize| match fields.get(i) {
            Some(Value::Number(n)) if n.is_finite() => Ok(*n),
            _ => Err(format!("Invalid SurfaceOptions number {i}")),
        };
        let text = |i: usize| {
            fields
                .get(i)
                .and_then(Value::as_str)
                .map(str::to_owned)
                .ok_or_else(|| format!("Invalid SurfaceOptions text {i}"))
        };
        let flag = |i: usize| match fields.get(i) {
            Some(Value::Bool(b)) => Ok(*b),
            _ => Err(format!("Invalid SurfaceOptions flag {i}")),
        };
        let scale = number(13)?.clamp(1.0, 1.2);
        Ok(Self {
            width: number(0)?.clamp(0.5, 1.0),
            card_height: number(1)?.clamp((184.0 * scale).round(), (248.0 * scale).round()),
            card_width: number(2)?.clamp((200.0 * scale).round(), (264.0 * scale).round()),
            padding: number(3)?.clamp((10.0 * scale).round(), (24.0 * scale).round()),
            gap: number(4)?.clamp((8.0 * scale).round(), (18.0 * scale).round()),
            location: text(5)?,
            margin: number(6)?.clamp(0.0, 24.0),
            radius: number(7)?.clamp((8.0 * scale).round(), (28.0 * scale).round()),
            columns: number(8)?.clamp(1.0, 2.0),
            motion: text(9)?,
            animate: flag(10)?,
            follow_cursor: flag(11)?,
            draggable: flag(12)?,
            scale,
            chrome: number(14)?.clamp(0.0, (80.0 * scale).round()),
            position: match fields.get(15) {
                Some(Value::List(items)) => match items.as_slice() {
                    [] => None,
                    [Value::Number(x), Value::Number(y)] if x.is_finite() && y.is_finite() => {
                        Some((x.clamp(0.0, 1.0), y.clamp(0.0, 1.0)))
                    }
                    _ => return Err("Invalid SurfaceOptions position".into()),
                },
                _ => return Err("Invalid SurfaceOptions position".into()),
            },
            capsule_width: number(16)?.max(0.0),
            bar_height: number(17)?.max(0.0),
            bar_width: number(18)?.max(0.0),
            resize: false,
            morph: false,
            share_visible: flag(19)?,
        })
    }
    pub fn side(&self) -> bool {
        self.location == "left" || self.location == "right"
    }
}
