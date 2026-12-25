//! Turns finger positions on one trackpad into Edge Slides, Corner Double-Taps and the three-finger
//! tap. Free of AppKit and hardware: frames go in, `Action`s come out.
//!
//! Based on SlideSense's `SlideEngine` (MIT, see THIRD_PARTY_NOTICES.md). Differences: four edges
//! and corners, an edge is chosen by the direction of the movement, levels follow the finger without
//! steps, and a finger that leaves its edge, a palm or a released Hold Key ends the slide.

/// A level an Edge Slide moves, from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Volume,
    Brightness,
    Keyboard,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EdgeRole {
    Off,
    Level(Level),
    Media,
    Scrub,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CornerRole {
    Off,
    Mute,
    Screenshot,
}

/// What each part of the trackpad does.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub left: EdgeRole,
    pub right: EdgeRole,
    pub top: EdgeRole,
    pub bottom: EdgeRole,
    /// Top left, top right, bottom left, bottom right.
    pub corners: [CornerRole; 4],
    pub middle_click: bool,
    /// How far an edge reaches into the trackpad, as a fraction of its width.
    pub width: f64,
    pub fine: bool,
    pub bottom_quarter: bool,
}

impl Default for Plan {
    /// The Basic Slides.
    fn default() -> Self {
        Self {
            left: EdgeRole::Level(Level::Brightness),
            right: EdgeRole::Level(Level::Volume),
            top: EdgeRole::Off,
            bottom: EdgeRole::Off,
            corners: [CornerRole::Off; 4],
            middle_click: false,
            width: 0.09,
            fine: false,
            bottom_quarter: false,
        }
    }
}

/// A finger on the glass: `x` from left to right and `y` from the person's side up, both 0 to 1;
/// `size` is the contact's longer axis in millimeters.
#[derive(Clone, Copy, Debug)]
pub struct Contact {
    pub id: i32,
    pub x: f64,
    pub y: f64,
    pub size: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Reading {
    At(f64),
    /// The display was asked and has not answered yet.
    Pending,
    /// Nothing here can be changed.
    Missing,
}

/// What the engine asks the Mac.
pub trait Host {
    /// Whether a touch may become a control now: not while typing, dragging or in a paused app.
    fn may_start(&self) -> bool;
    /// Whether the hold key is down, or none is asked for.
    fn held(&self) -> bool;
    fn level(&self, level: Level) -> Reading;
    /// Whether what a slide moves can still be changed; a monitor may stop answering.
    fn answers(&self, level: Level) -> bool;
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Set(Level, f64),
    /// The slide passed a step the person should feel.
    Tick,
    Unavailable(Level),
    Next,
    Previous,
    PlayPause,
    Forward,
    Back,
    Mute,
    Screenshot,
    MiddleClick,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Edge {
    Left,
    Right,
    Top,
    Bottom,
}

/// Trackpads are about this much wider than high, so equal fractions are not equal distances.
const ASPECT: f64 = 1.6;
/// The movement that makes a touch a slide, as a fraction of the trackpad's height.
const START: f64 = 0.025;
/// The share of an edge a finger travels to move a level from one end to the other.
const TRAVEL: f64 = 0.75;
/// The keyboard's volume keys have 16 steps; fine steps are a quarter of one.
const STEPS: f64 = 16.;
const FINE: f64 = 4.;
/// Smaller changes of a level are not worth a call to the system.
const RESOLUTION: f64 = 0.002;
/// A finger may drift this far off its edge while sliding, as a fraction of the trackpad's width.
const DRIFT: f64 = 0.1;
/// Contacts this long, in millimeters, are palms.
const PALM: f64 = 20.;
/// Trackpads lose a finger now and then: one that is back this soon and this near goes on sliding.
const LOST: (f64, f64) = (0.12, 0.08);
/// The movement along an edge that skips a track, and the one that sends one arrow key.
const SKIP: f64 = 0.12;
const SCRUB: f64 = 0.04;
/// A tap is shorter than this, and the second tap of a double-tap lands this soon, in seconds.
const TAP: f64 = 0.3;
const DOUBLE_TAP: f64 = 0.35;
/// A corner's size, as fractions of the trackpad's width and height.
const CORNER: (f64, f64) = (0.12, 0.19);
/// Both taps of a double-tap land within this distance, as a fraction of the trackpad's height.
const TOGETHER: f64 = 0.25;
/// Where the lower quarter ends.
const QUARTER: f64 = 0.25;

impl Plan {
    fn role(&self, edge: Edge) -> EdgeRole {
        match edge {
            Edge::Left => self.left,
            Edge::Right => self.right,
            Edge::Top => self.top,
            Edge::Bottom => self.bottom,
        }
    }
    /// How far a point is inside the trackpad from an edge, as a fraction of the trackpad's width.
    fn depth(edge: Edge, x: f64, y: f64) -> f64 {
        match edge {
            Edge::Left => x,
            Edge::Right => 1. - x,
            Edge::Top => (1. - y) / ASPECT,
            Edge::Bottom => y / ASPECT,
        }
    }
    /// The edge a slide from this point in this direction follows, when it does something.
    fn edge(&self, x: f64, y: f64, vertical: bool) -> Option<Edge> {
        let edges = if vertical {
            [Edge::Left, Edge::Right]
        } else {
            [Edge::Bottom, Edge::Top]
        };
        if vertical && self.bottom_quarter && y > QUARTER {
            return None;
        }
        edges.into_iter().find(|edge| {
            self.role(*edge) != EdgeRole::Off && Self::depth(*edge, x, y) <= self.width
        })
    }
    /// What a double-tap here does. A corner that is on wins over the edges it lies on.
    fn tap(&self, x: f64, y: f64) -> Option<Action> {
        let (left, right) = (x <= CORNER.0, x >= 1. - CORNER.0);
        let (top, bottom) = (y >= 1. - CORNER.1, y <= CORNER.1);
        let corner = [top && left, top && right, bottom && left, bottom && right]
            .iter()
            .position(|here| *here)
            .map_or(CornerRole::Off, |i| self.corners[i]);
        match corner {
            CornerRole::Mute => Some(Action::Mute),
            CornerRole::Screenshot => Some(Action::Screenshot),
            CornerRole::Off => self
                .edge(x, y, false)
                .filter(|edge| self.role(*edge) == EdgeRole::Media)
                .map(|_| Action::PlayPause),
        }
    }
}

struct Touch {
    id: i32,
    /// Where and when the finger landed.
    from: (f64, f64),
    at: f64,
    kind: Kind,
}
enum Kind {
    /// Landed and not moved yet.
    Resting,
    Slide(Slide),
    /// Not one of ours; the finger has to lift before anything can start.
    Ignored,
}
struct Slide {
    edge: Edge,
    /// The finger's position along the edge from which the movement counts.
    anchor: f64,
    motion: Motion,
}
enum Motion {
    /// The level is not known yet; the finger's movement counts from when it is.
    Waiting(Level),
    Level(Fader),
    Media {
        skipped: bool,
    },
    Scrub,
}
struct Fader {
    level: Level,
    /// The value at the slide's anchor.
    start: f64,
    sent: f64,
    /// The last step felt, in steps; between two steps where a slide starts.
    step: f64,
}
/// Every finger from the first that lands to the last that lifts.
struct Group {
    at: f64,
    from: Vec<(i32, f64, f64)>,
    most: usize,
    /// Nothing moved, and the first finger was allowed to start something.
    still: bool,
}

/// The distance between two points, as a fraction of the trackpad's height.
fn distance(a: (f64, f64), b: (f64, f64)) -> f64 {
    ((a.0 - b.0) * ASPECT).hypot(a.1 - b.1)
}

impl Touch {
    fn land(finger: &Contact, at: f64, host: &impl Host) -> Self {
        Self {
            id: finger.id,
            at,
            from: (finger.x, finger.y),
            kind: if host.may_start() {
                Kind::Resting
            } else {
                Kind::Ignored
            },
        }
    }
}
/// Where a slide was when its finger disappeared.
struct Lost {
    slide: Slide,
    at: f64,
    point: (f64, f64),
}

struct Tap {
    action: Action,
    at: f64,
    point: (f64, f64),
}

#[derive(Default)]
pub struct Engine {
    touch: Option<Touch>,
    /// Contacts that were a palm once stay one until they lift.
    palms: Vec<i32>,
    point: (f64, f64),
    lost: Option<Lost>,
    group: Option<Group>,
    /// The last tap, waiting for a second one.
    tapped: Option<Tap>,
}

impl Engine {
    /// One report of the trackpad: every contact that touches it at `at` seconds.
    pub fn frame(
        &mut self,
        at: f64,
        contacts: &[Contact],
        plan: &Plan,
        host: &impl Host,
    ) -> Vec<Action> {
        let mut actions = Vec::new();
        self.palms.retain(|id| contacts.iter().any(|c| c.id == *id));
        for contact in contacts {
            if contact.size >= PALM && !self.palms.contains(&contact.id) {
                self.palms.push(contact.id);
            }
        }
        let fingers: Vec<&Contact> = contacts
            .iter()
            .filter(|c| !self.palms.contains(&c.id))
            .collect();
        let Some(finger) = fingers.first() else {
            self.lift(at, plan, host, &mut actions);
            return actions;
        };
        self.group
            .get_or_insert_with(|| Group {
                at,
                from: Vec::new(),
                most: 0,
                still: host.may_start(),
            })
            .add(&fingers);
        let near = |point| distance((finger.x, finger.y), point) <= LOST.1;
        let mut touch = match self.touch.take() {
            Some(mut touch) if touch.id != finger.id => match touch.kind {
                Kind::Ignored => touch,
                Kind::Slide(_) if near(self.point) => {
                    touch.id = finger.id;
                    touch
                }
                _ => Touch::land(finger, at, host),
            },
            Some(touch) => touch,
            None => match self.lost.take() {
                Some(lost) if at - lost.at <= LOST.0 && near(lost.point) => Touch {
                    id: finger.id,
                    from: lost.point,
                    at,
                    kind: Kind::Slide(lost.slide),
                },
                _ => Touch::land(finger, at, host),
            },
        };
        // More fingers are a gesture of macOS.
        if fingers.len() > 1 || (matches!(touch.kind, Kind::Slide(_)) && !host.held()) {
            touch.kind = Kind::Ignored;
        }
        if let Kind::Resting = touch.kind {
            let (dx, dy) = ((finger.x - touch.from.0) * ASPECT, finger.y - touch.from.1);
            if dx.hypot(dy) >= START && !host.may_start() {
                // It rested here before the typing or the drag began.
                touch.kind = Kind::Ignored;
            } else if dx.hypot(dy) >= START {
                let vertical = dy.abs() > dx.abs();
                touch.kind = Self::start(finger, touch.from, vertical, plan, host);
            }
        }
        if let Kind::Slide(slide) = &mut touch.kind {
            if Plan::depth(slide.edge, finger.x, finger.y) > plan.width + DRIFT {
                touch.kind = Kind::Ignored;
            } else if let Err(level) = slide.check(finger, plan, host) {
                actions.push(Action::Unavailable(level));
                touch.kind = Kind::Ignored;
            } else {
                slide.follow(finger, plan, &mut actions);
            }
        }
        self.point = (finger.x, finger.y);
        self.touch = Some(touch);
        actions
    }

    fn lift(&mut self, at: f64, plan: &Plan, host: &impl Host, actions: &mut Vec<Action>) {
        let group = self.group.take();
        let earlier = self.tapped.take();
        let Some(touch) = self.touch.take() else {
            return;
        };
        let brief = at - touch.at <= TAP;
        match touch.kind {
            // A second slide on the same spot is a second track, not the rest of the first one.
            Kind::Slide(slide) if !matches!(slide.motion, Motion::Media { .. }) => {
                self.lost = Some(Lost {
                    slide,
                    at,
                    point: self.point,
                });
            }
            Kind::Resting if brief && host.held() => {
                let Some(action) = plan.tap(touch.from.0, touch.from.1) else {
                    return;
                };
                match earlier {
                    Some(first)
                        if first.action == action
                            && touch.at - first.at <= DOUBLE_TAP
                            && distance(first.point, touch.from) <= TOGETHER =>
                    {
                        actions.push(action);
                    }
                    _ => {
                        self.tapped = Some(Tap {
                            action,
                            at,
                            point: touch.from,
                        });
                    }
                }
            }
            Kind::Ignored
                if plan.middle_click
                    && host.held()
                    && group.is_some_and(|g| g.still && g.most == 3 && at - g.at <= TAP) =>
            {
                actions.push(Action::MiddleClick);
            }
            _ => {}
        }
    }

    fn start(
        finger: &Contact,
        from: (f64, f64),
        vertical: bool,
        plan: &Plan,
        host: &impl Host,
    ) -> Kind {
        if !host.held() {
            return Kind::Ignored;
        }
        let Some(edge) = plan.edge(from.0, from.1, vertical) else {
            return Kind::Ignored;
        };
        let motion = match plan.role(edge) {
            EdgeRole::Level(level) => Motion::Waiting(level),
            EdgeRole::Media => Motion::Media { skipped: false },
            EdgeRole::Scrub => Motion::Scrub,
            EdgeRole::Off => return Kind::Ignored,
        };
        Kind::Slide(Slide {
            edge,
            anchor: Slide::along(edge, finger),
            motion,
        })
    }

    /// When the finger landed that slides or still may, so its pointer position can be told apart
    /// from the one before.
    pub fn landed(&self) -> Option<f64> {
        self.touch
            .as_ref()
            .filter(|touch| !matches!(touch.kind, Kind::Ignored))
            .map(|touch| touch.at)
    }

    /// Whether a slide is moving something, so the pointer should stay where it was.
    pub fn sliding(&self) -> bool {
        matches!(
            &self.touch,
            Some(Touch {
                kind: Kind::Slide(_),
                ..
            })
        )
    }
}

impl Group {
    fn add(&mut self, fingers: &[&Contact]) {
        self.most = self.most.max(fingers.len());
        for finger in fingers {
            match self.from.iter().find(|(id, ..)| *id == finger.id) {
                Some((_, x, y)) => {
                    self.still &= ((finger.x - x) * ASPECT).hypot(finger.y - y) < START;
                }
                None => self.from.push((finger.id, finger.x, finger.y)),
            }
        }
    }
}

impl Slide {
    fn along(edge: Edge, finger: &Contact) -> f64 {
        match edge {
            Edge::Left | Edge::Right => finger.y,
            Edge::Top | Edge::Bottom => finger.x,
        }
    }
    /// Looks up the level once it is known; the level comes back as an error when it cannot change.
    fn check(&mut self, finger: &Contact, plan: &Plan, host: &impl Host) -> Result<(), Level> {
        match &self.motion {
            Motion::Waiting(level) => match host.level(*level) {
                Reading::At(value) => {
                    self.anchor = Self::along(self.edge, finger);
                    self.motion = Motion::Level(Fader {
                        level: *level,
                        start: value,
                        sent: value,
                        step: value * Fader::steps(plan),
                    });
                    Ok(())
                }
                Reading::Pending => Ok(()),
                Reading::Missing => Err(*level),
            },
            Motion::Level(fader) if !host.answers(fader.level) => Err(fader.level),
            _ => Ok(()),
        }
    }
    fn follow(&mut self, finger: &Contact, plan: &Plan, actions: &mut Vec<Action>) {
        let along = Self::along(self.edge, finger);
        let moved = along - self.anchor;
        match &mut self.motion {
            Motion::Waiting(_) => {}
            Motion::Level(fader) => {
                let travel = TRAVEL * if plan.fine { FINE } else { 1. };
                let wanted = fader.start + moved / travel;
                let value = wanted.clamp(0., 1.);
                if value != wanted {
                    // Past an end: turning around moves the level at once.
                    self.anchor = along;
                    fader.start = value;
                }
                fader.move_to(value, plan, actions);
            }
            Motion::Media { skipped } => {
                if !*skipped && moved.abs() >= SKIP {
                    *skipped = true;
                    actions.push(if moved > 0. {
                        Action::Next
                    } else {
                        Action::Previous
                    });
                    actions.push(Action::Tick);
                }
            }
            Motion::Scrub => {
                let action = if moved > 0. {
                    Action::Forward
                } else {
                    Action::Back
                };
                let steps = (moved.abs() / SCRUB).floor();
                self.anchor += steps * SCRUB * moved.signum();
                for _ in 0..steps as usize {
                    actions.push(action);
                }
                if steps > 0. {
                    actions.push(Action::Tick);
                }
            }
        }
    }
}

impl Fader {
    fn steps(plan: &Plan) -> f64 {
        if plan.fine { STEPS * FINE } else { STEPS }
    }
    fn move_to(&mut self, value: f64, plan: &Plan, actions: &mut Vec<Action>) {
        let end = value == 0. || value == 1.;
        if (value - self.sent).abs() >= RESOLUTION || (end && value != self.sent) {
            self.sent = value;
            actions.push(Action::Set(self.level, value));
        }
        // A step is felt once: the finger has to reach the next one, so it cannot rattle on a border.
        let now = value * Self::steps(plan);
        if now >= self.step.floor() + 1. {
            self.step = now.floor();
            actions.push(Action::Tick);
        } else if now <= self.step.ceil() - 1. {
            self.step = now.ceil();
            actions.push(Action::Tick);
        }
    }
}

#[cfg(test)]
#[path = "engine_tests.rs"]
mod tests;
