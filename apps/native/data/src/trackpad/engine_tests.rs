use super::*;

/// A Mac at half volume, brightness and keyboard light where everything is allowed.
struct Mac {
    may_start: bool,
    held: bool,
    level: Reading,
    answers: bool,
}
impl Default for Mac {
    fn default() -> Self {
        Self {
            may_start: true,
            held: true,
            level: Reading::At(0.5),
            answers: true,
        }
    }
}
impl Host for Mac {
    fn may_start(&self) -> bool {
        self.may_start
    }
    fn held(&self) -> bool {
        self.held
    }
    fn level(&self, _: Level) -> Reading {
        self.level
    }
    fn answers(&self, _: Level) -> bool {
        self.answers
    }
}

/// A person with a trackpad: every call moves time on and collects what the engine asked for.
#[derive(Default)]
struct Pad {
    engine: Engine,
    plan: Plan,
    mac: Mac,
    at: f64,
    actions: Vec<Action>,
    next: i32,
}
const FINGER: f64 = 9.;
const PALM: f64 = 30.;
fn finger(id: i32, x: f64, y: f64) -> Contact {
    Contact {
        id,
        x,
        y,
        size: FINGER,
    }
}
impl Pad {
    fn with(change: impl FnOnce(&mut Plan)) -> Self {
        let mut pad = Self::default();
        change(&mut pad.plan);
        pad
    }
    fn touch(&mut self, contacts: &[Contact]) {
        self.at += 0.01;
        let actions = self.engine.frame(self.at, contacts, &self.plan, &self.mac);
        self.actions.extend(actions);
    }
    /// One finger moves from one point to the other in a fifth of a second and stays down.
    fn drag(&mut self, from: (f64, f64), to: (f64, f64)) {
        for i in 0..=20 {
            let t = f64::from(i) / 20.;
            self.touch(&[finger(
                self.next,
                from.0 + (to.0 - from.0) * t,
                from.1 + (to.1 - from.1) * t,
            )]);
        }
    }
    fn lift(&mut self) {
        self.touch(&[]);
        self.next += 1;
    }
    fn slide(&mut self, from: (f64, f64), to: (f64, f64)) {
        self.drag(from, to);
        self.lift();
    }
    fn tap(&mut self, x: f64, y: f64) {
        for _ in 0..5 {
            self.touch(&[finger(self.next, x, y)]);
        }
        self.lift();
    }
    fn wait(&mut self, seconds: f64) {
        self.at += seconds;
    }
    fn last(&self, level: Level) -> Option<f64> {
        self.actions.iter().rev().find_map(|a| match a {
            Action::Set(l, value) if *l == level => Some(*value),
            _ => None,
        })
    }
    fn count(&self, action: Action) -> usize {
        self.actions.iter().filter(|a| **a == action).count()
    }
}

#[test]
fn sliding_up_the_right_edge_raises_the_volume_from_where_it_is() {
    let mut pad = Pad::default();
    pad.slide((0.97, 0.3), (0.97, 0.5));
    let volume = pad.last(Level::Volume).expect("the volume moved");
    assert!(volume > 0.65 && volume < 0.85, "{volume}");
    assert_eq!(pad.last(Level::Brightness), None);
    let first = pad.actions.iter().find_map(|a| match a {
        Action::Set(_, v) => Some(*v),
        _ => None,
    });
    assert!(first.is_some_and(|v| (v - 0.5).abs() < 0.05), "no jump");
}

#[test]
fn sliding_down_the_left_edge_lowers_the_brightness() {
    let mut pad = Pad::default();
    pad.slide((0.03, 0.7), (0.03, 0.5));
    let brightness = pad.last(Level::Brightness).expect("the brightness moved");
    assert!(brightness > 0.15 && brightness < 0.35, "{brightness}");
}

#[test]
fn a_level_stops_at_both_ends_and_turns_around_at_once() {
    let mut pad = Pad::default();
    pad.drag((0.97, 0.1), (0.97, 0.9));
    assert_eq!(pad.last(Level::Volume), Some(1.));
    pad.drag((0.97, 0.9), (0.97, 0.85));
    assert!(pad.last(Level::Volume).is_some_and(|v| v < 0.97));
    pad.lift();
    pad.slide((0.97, 0.9), (0.97, 0.1));
    assert_eq!(pad.last(Level::Volume), Some(0.));
}

#[test]
fn a_step_is_felt_once_and_a_trembling_finger_does_not_rattle() {
    let mut pad = Pad::default();
    // From a half to the end are eight of the sixteen steps.
    pad.slide((0.97, 0.1), (0.97, 0.9));
    assert_eq!(pad.count(Action::Tick), 8);
    let mut pad = Pad::default();
    pad.drag((0.97, 0.3), (0.97, 0.42));
    let felt = pad.count(Action::Tick);
    for i in 0..40 {
        pad.touch(&[finger(0, 0.97, if i % 2 == 0 { 0.418 } else { 0.422 })]);
    }
    assert!(pad.count(Action::Tick) <= felt + 1);
}

#[test]
fn fine_steps_move_a_quarter_as_far() {
    let mut pad = Pad::with(|plan| plan.fine = true);
    pad.slide((0.97, 0.2), (0.97, 0.8));
    let volume = pad.last(Level::Volume).expect("the volume moved");
    assert!(volume > 0.65 && volume < 0.72, "{volume}");
}

#[test]
fn touches_in_the_middle_and_movements_across_an_edge_do_nothing() {
    let mut pad = Pad::default();
    pad.slide((0.5, 0.2), (0.5, 0.8));
    // Into an edge from the middle, and off an edge towards the middle.
    pad.slide((0.6, 0.5), (0.98, 0.9));
    pad.slide((0.98, 0.5), (0.5, 0.52));
    assert_eq!(pad.actions, []);
}

#[test]
fn a_tap_on_an_edge_does_nothing() {
    let mut pad = Pad::default();
    pad.tap(0.98, 0.5);
    pad.tap(0.98, 0.5);
    assert_eq!(pad.actions, []);
}

#[test]
fn a_second_finger_ends_the_slide_until_all_fingers_lift() {
    let mut pad = Pad::default();
    pad.drag((0.97, 0.3), (0.97, 0.4));
    let before = pad.actions.len();
    pad.touch(&[finger(0, 0.97, 0.45), finger(1, 0.8, 0.45)]);
    assert!(!pad.engine.sliding());
    pad.drag((0.97, 0.45), (0.97, 0.7));
    assert_eq!(pad.actions.len(), before);
    pad.lift();
    pad.slide((0.97, 0.3), (0.97, 0.5));
    assert!(pad.actions.len() > before);
}

#[test]
fn two_finger_scrolling_on_an_edge_does_nothing() {
    let mut pad = Pad::default();
    // The fingers never land in the same frame.
    pad.touch(&[finger(0, 0.97, 0.3)]);
    for i in 0..20 {
        let y = 0.3 + f64::from(i) * 0.02;
        pad.touch(&[finger(0, 0.97, y), finger(1, 0.85, y)]);
    }
    // One of the two lifts first.
    pad.drag((0.97, 0.7), (0.97, 0.75));
    pad.lift();
    assert_eq!(pad.actions, []);
}

#[test]
fn a_palm_does_nothing_and_does_not_stop_a_finger() {
    let palm = |y| Contact {
        id: 7,
        x: 0.97,
        y,
        size: PALM,
    };
    let mut pad = Pad::default();
    for i in 0..20 {
        pad.touch(&[palm(0.3 + f64::from(i) * 0.02)]);
    }
    pad.lift();
    assert_eq!(pad.actions, []);
    for i in 0..20 {
        pad.touch(&[palm(0.1), finger(8, 0.03, 0.3 + f64::from(i) * 0.02)]);
    }
    assert!(pad.last(Level::Brightness).is_some_and(|v| v > 0.8));
}

#[test]
fn a_contact_that_grows_into_a_palm_ends_its_slide_for_good() {
    let mut pad = Pad::default();
    pad.drag((0.97, 0.3), (0.97, 0.4));
    let before = pad.actions.len();
    for (i, size) in [PALM, FINGER, FINGER, FINGER].into_iter().enumerate() {
        pad.touch(&[Contact {
            id: 0,
            x: 0.97,
            y: 0.45 + i as f64 * 0.05,
            size,
        }]);
    }
    assert_eq!(pad.actions.len(), before);
}

#[test]
fn nothing_starts_while_typing_even_when_the_typing_stops_under_the_finger() {
    let mut pad = Pad::default();
    pad.mac.may_start = false;
    pad.drag((0.97, 0.3), (0.97, 0.4));
    pad.mac.may_start = true;
    pad.drag((0.97, 0.4), (0.97, 0.6));
    pad.lift();
    assert_eq!(pad.actions, []);
}

#[test]
fn the_hold_key_has_to_be_down_for_the_whole_slide() {
    let mut pad = Pad::default();
    pad.mac.held = false;
    pad.slide((0.97, 0.3), (0.97, 0.6));
    assert_eq!(pad.actions, []);
    pad.mac.held = true;
    pad.drag((0.97, 0.3), (0.97, 0.4));
    let before = pad.actions.len();
    assert!(before > 0);
    pad.mac.held = false;
    pad.drag((0.97, 0.4), (0.97, 0.6));
    assert_eq!(pad.actions.len(), before);
}

#[test]
fn a_finger_that_leaves_the_edge_ends_the_slide() {
    let mut pad = Pad::default();
    pad.drag((0.97, 0.3), (0.97, 0.5));
    pad.drag((0.97, 0.5), (0.6, 0.55));
    assert!(!pad.engine.sliding());
    let before = pad.actions.len();
    pad.drag((0.6, 0.55), (0.97, 0.9));
    assert_eq!(pad.actions.len(), before);
}

#[test]
fn a_contact_lost_for_a_moment_continues_its_slide() {
    let mut pad = Pad::default();
    pad.drag((0.97, 0.3), (0.97, 0.4));
    pad.touch(&[]);
    let before = pad.last(Level::Volume);
    // The trackpad reports the same finger under a new number.
    pad.touch(&[finger(5, 0.97, 0.405)]);
    pad.touch(&[finger(5, 0.97, 0.415)]);
    assert!(pad.engine.sliding());
    assert!(pad.last(Level::Volume) > before);
}

#[test]
fn a_display_that_cannot_be_dimmed_is_reported_once_per_touch() {
    let mut pad = Pad::default();
    pad.mac.level = Reading::Missing;
    pad.slide((0.03, 0.3), (0.03, 0.8));
    assert_eq!(pad.actions, [Action::Unavailable(Level::Brightness)]);
}

#[test]
fn a_slide_waits_for_a_display_that_answers_late_and_does_not_jump() {
    let mut pad = Pad::default();
    pad.mac.level = Reading::Pending;
    pad.drag((0.03, 0.2), (0.03, 0.4));
    assert_eq!(pad.actions, []);
    pad.mac.level = Reading::At(0.3);
    pad.drag((0.03, 0.4), (0.03, 0.45));
    let brightness = pad.last(Level::Brightness).expect("the brightness moved");
    assert!(brightness > 0.3 && brightness < 0.4, "{brightness}");
}

#[test]
fn bottom_quarter_only_ignores_slides_that_start_higher() {
    let mut pad = Pad::with(|plan| plan.bottom_quarter = true);
    pad.slide((0.97, 0.5), (0.97, 0.8));
    assert_eq!(pad.actions, []);
    pad.slide((0.97, 0.1), (0.97, 0.3));
    assert!(pad.last(Level::Volume).is_some());
}

fn media(plan: &mut Plan) {
    plan.top = EdgeRole::Media;
    plan.bottom = EdgeRole::Level(Level::Keyboard);
}

#[test]
fn a_slide_on_a_media_edge_skips_one_track_in_its_direction() {
    let mut pad = Pad::with(media);
    pad.slide((0.3, 0.97), (0.8, 0.97));
    assert_eq!(pad.count(Action::Next), 1);
    assert_eq!(pad.count(Action::Previous), 0);
    pad.slide((0.8, 0.97), (0.3, 0.97));
    assert_eq!(pad.count(Action::Previous), 1);
}

#[test]
fn only_a_double_tap_on_a_media_edge_plays_or_pauses() {
    let mut pad = Pad::with(media);
    pad.tap(0.5, 0.97);
    pad.wait(0.6);
    pad.tap(0.5, 0.97);
    assert_eq!(pad.actions, []);
    pad.wait(0.1);
    pad.tap(0.5, 0.97);
    assert_eq!(pad.actions, [Action::PlayPause]);
    // The third tap of a row starts over.
    pad.wait(0.1);
    pad.tap(0.5, 0.97);
    assert_eq!(pad.actions, [Action::PlayPause]);
}

#[test]
fn the_bottom_edge_moves_the_keyboard_light_from_left_to_right() {
    let mut pad = Pad::with(media);
    pad.slide((0.3, 0.03), (0.5, 0.03));
    assert!(pad.last(Level::Keyboard).is_some_and(|v| v > 0.6));
}

#[test]
fn in_a_corner_the_direction_chooses_the_edge() {
    let mut pad = Pad::with(media);
    pad.slide((0.98, 0.98), (0.98, 0.7));
    assert!(pad.last(Level::Volume).is_some_and(|v| v < 0.4));
    assert_eq!(pad.count(Action::Previous), 0);
    pad.actions.clear();
    pad.slide((0.98, 0.98), (0.6, 0.98));
    assert_eq!(pad.count(Action::Previous), 1);
    assert_eq!(pad.last(Level::Volume), None);
}

#[test]
fn scrubbing_steps_forward_and_back_with_the_finger() {
    let mut pad = Pad::with(|plan| plan.top = EdgeRole::Scrub);
    pad.drag((0.2, 0.97), (0.6, 0.97));
    let forward = pad.count(Action::Forward);
    assert!((7..=11).contains(&forward), "{forward}");
    pad.drag((0.6, 0.97), (0.4, 0.97));
    assert!((3..=6).contains(&pad.count(Action::Back)));
}

#[test]
fn a_corner_double_tap_runs_only_its_own_corner() {
    let mut pad = Pad::with(|plan| {
        plan.corners[1] = CornerRole::Mute;
        plan.corners[2] = CornerRole::Screenshot;
    });
    pad.tap(0.96, 0.95);
    pad.wait(0.1);
    pad.tap(0.96, 0.95);
    assert_eq!(pad.actions, [Action::Mute]);
    // One tap in each corner is no double-tap.
    pad.tap(0.96, 0.95);
    pad.wait(0.1);
    pad.tap(0.04, 0.05);
    assert_eq!(pad.actions, [Action::Mute]);
    pad.wait(0.1);
    pad.tap(0.04, 0.05);
    assert_eq!(pad.actions, [Action::Mute, Action::Screenshot]);
    // These two are off.
    for _ in 0..2 {
        pad.tap(0.04, 0.95);
        pad.tap(0.96, 0.05);
    }
    assert_eq!(pad.actions.len(), 2);
}

#[test]
fn a_slide_out_of_a_corner_still_moves_its_edge_and_is_no_tap() {
    let mut pad = Pad::with(|plan| plan.corners[1] = CornerRole::Mute);
    pad.tap(0.97, 0.95);
    pad.slide((0.97, 0.95), (0.97, 0.7));
    pad.tap(0.97, 0.95);
    assert!(pad.last(Level::Volume).is_some());
    assert_eq!(pad.count(Action::Mute), 0);
}

#[test]
fn resting_in_a_corner_is_no_tap() {
    let mut pad = Pad::with(|plan| plan.corners[1] = CornerRole::Mute);
    for _ in 0..2 {
        pad.touch(&[finger(pad.next, 0.97, 0.95)]);
        pad.wait(0.6);
        pad.touch(&[finger(pad.next, 0.97, 0.95)]);
        pad.lift();
    }
    assert_eq!(pad.actions, []);
}

/// Three fingers that land and lift one after the other.
fn three(pad: &mut Pad, moved: f64) {
    let all = |y| {
        [
            finger(1, 0.3, 0.5 + y),
            finger(2, 0.45, 0.55 + y),
            finger(3, 0.6, 0.5 + y),
        ]
    };
    pad.touch(&all(0.)[..1]);
    pad.touch(&all(0.)[..2]);
    pad.touch(&all(0.));
    pad.touch(&all(moved));
    pad.touch(&all(moved)[1..]);
    pad.lift();
}

#[test]
fn a_three_finger_tap_is_one_middle_click_when_it_is_on() {
    let mut pad = Pad::default();
    three(&mut pad, 0.);
    assert_eq!(pad.actions, []);
    pad.plan.middle_click = true;
    three(&mut pad, 0.);
    assert_eq!(pad.actions, [Action::MiddleClick]);
    // A swipe, and a tap with four fingers.
    three(&mut pad, 0.2);
    let four: Vec<_> = (0..4)
        .map(|i| finger(i, 0.2 + f64::from(i) * 0.15, 0.5))
        .collect();
    pad.touch(&four);
    pad.touch(&four[1..]);
    pad.lift();
    assert_eq!(pad.actions, [Action::MiddleClick]);
}

#[test]
fn taps_ask_for_the_hold_key_and_do_nothing_while_typing() {
    let mut pad = Pad::with(|plan| {
        plan.corners[1] = CornerRole::Mute;
        plan.middle_click = true;
    });
    for (may_start, held) in [(false, true), (true, false)] {
        pad.mac.may_start = may_start;
        pad.mac.held = held;
        pad.tap(0.97, 0.95);
        pad.tap(0.97, 0.95);
        three(&mut pad, 0.);
    }
    assert_eq!(pad.actions, []);
}

#[test]
fn a_finger_that_rested_before_the_typing_or_the_click_started_does_nothing() {
    let mut pad = Pad::default();
    pad.touch(&[finger(0, 0.97, 0.3)]);
    pad.mac.may_start = false;
    pad.drag((0.97, 0.3), (0.97, 0.6));
    assert_eq!(pad.actions, []);
    assert!(!pad.engine.sliding());
}

#[test]
fn the_pointer_is_held_while_a_display_has_not_answered() {
    let mut pad = Pad::default();
    pad.mac.level = Reading::Pending;
    pad.drag((0.03, 0.3), (0.03, 0.5));
    assert!(pad.engine.sliding());
    assert_eq!(pad.actions, []);
}

#[test]
fn a_display_that_stops_answering_ends_the_slide_and_is_reported_once() {
    let mut pad = Pad::default();
    pad.drag((0.03, 0.3), (0.03, 0.4));
    pad.actions.clear();
    pad.mac.answers = false;
    pad.drag((0.03, 0.4), (0.03, 0.6));
    assert_eq!(pad.actions, [Action::Unavailable(Level::Brightness)]);
}

#[test]
fn two_taps_far_apart_are_no_double_tap() {
    let mut pad = Pad::with(|plan| {
        media(plan);
        plan.corners[2] = CornerRole::Mute;
        plan.corners[3] = CornerRole::Mute;
    });
    pad.tap(0.04, 0.05);
    pad.tap(0.96, 0.05);
    pad.wait(1.);
    pad.tap(0.2, 0.97);
    pad.tap(0.8, 0.97);
    assert_eq!(pad.actions, []);
}
