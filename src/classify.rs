//! Trackpad-or-mouse classification and the reversal math. Pure logic on
//! fields the event tap extracted; no OS calls.
//!
//! Trackpads report two or more touching fingers through gesture events just
//! before and during a scroll. Wheel mice report none, and the Magic Mouse
//! scrolls with one. A phased gesture is decided once, at its start, and that
//! decision holds through its momentum, after the fingers have lifted.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Source {
    Trackpad,
    Mouse,
}

/// `CGScrollPhase` values.
#[allow(dead_code)] // Full set kept for readability and tests.
pub mod phase {
    pub const NONE: i64 = 0;
    pub const BEGAN: i64 = 1;
    pub const CHANGED: i64 = 2;
    pub const ENDED: i64 = 4;
    pub const CANCELLED: i64 = 8;
    pub const MAY_BEGIN: i64 = 128;
}

/// `CGMomentumScrollPhase` values.
#[allow(dead_code)]
pub mod momentum {
    pub const NONE: i64 = 0;
    pub const BEGIN: i64 = 1;
    pub const CONTINUE: i64 = 2;
    pub const END: i64 = 3;
}

/// How recently two or more fingers must have been touching for a new
/// scroll to count as trackpad input.
pub const TOUCH_WINDOW_NS: u64 = 150_000_000;

#[derive(Clone, Copy, Debug, Default)]
pub struct ScrollSample {
    pub continuous: bool,
    pub scroll_phase: i64,
    pub momentum_phase: i64,
}

#[derive(Debug, Default)]
pub struct Classifier {
    touches: usize,
    last_multitouch_ns: Option<u64>,
    /// Decision for the current phased gesture, kept through its momentum.
    latched: Option<Source>,
}

impl Classifier {
    pub fn observe_touches(&mut self, touches: usize, now_ns: u64) {
        self.touches = touches;
        if touches >= 2 {
            self.last_multitouch_ns = Some(now_ns);
        }
    }

    pub fn classify(&mut self, sample: ScrollSample, now_ns: u64) -> Source {
        // Discrete wheel clicks; trackpads never send these.
        if !sample.continuous {
            return Source::Mouse;
        }
        let phased = sample.scroll_phase != phase::NONE || sample.momentum_phase != momentum::NONE;
        if !phased {
            // Smooth-scrolling mice: continuous, but no gesture to latch onto.
            return self.decide_by_touches(now_ns);
        }
        let starts_gesture = matches!(sample.scroll_phase, phase::BEGAN | phase::MAY_BEGIN);
        match self.latched {
            Some(source) if !starts_gesture => source,
            _ => {
                let source = self.decide_by_touches(now_ns);
                self.latched = Some(source);
                source
            }
        }
    }

    fn decide_by_touches(&self, now_ns: u64) -> Source {
        let recent = self
            .last_multitouch_ns
            .is_some_and(|t| now_ns.saturating_sub(t) <= TOUCH_WINDOW_NS);
        if self.touches >= 2 || recent {
            Source::Trackpad
        } else {
            Source::Mouse
        }
    }
}

/// Only mice are reversed, and only when Natural scrolling made them
/// natural in the first place.
pub fn should_reverse(source: Source, enabled: bool, natural_scrolling: bool) -> bool {
    enabled && natural_scrolling && source == Source::Mouse
}

/// The scroll fields Flipy rewrites, as (vertical, horizontal) pairs.
/// Apps read different ones, so they are negated together.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct ScrollDeltas {
    pub delta: [i64; 2],
    pub fixed: [f64; 2],
    pub point: [f64; 2],
}

impl ScrollDeltas {
    pub fn reversed(self) -> Self {
        Self {
            delta: self.delta.map(|v| -v),
            fixed: self.fixed.map(|v| -v),
            point: self.point.map(|v| -v),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: u64 = 1_000_000;

    fn wheel() -> ScrollSample {
        ScrollSample::default()
    }

    fn phased(scroll_phase: i64, momentum_phase: i64) -> ScrollSample {
        ScrollSample {
            continuous: true,
            scroll_phase,
            momentum_phase,
        }
    }

    #[test]
    fn discrete_wheel_is_mouse_even_with_fingers_on_trackpad() {
        let mut c = Classifier::default();
        c.observe_touches(2, 0);
        assert_eq!(c.classify(wheel(), MS), Source::Mouse);
    }

    #[test]
    fn trackpad_flick_stays_trackpad_through_momentum() {
        let mut c = Classifier::default();
        c.observe_touches(2, 0);
        assert_eq!(
            c.classify(phased(phase::BEGAN, 0), 10 * MS),
            Source::Trackpad
        );
        assert_eq!(
            c.classify(phased(phase::CHANGED, 0), 20 * MS),
            Source::Trackpad
        );
        c.observe_touches(0, 30 * MS);
        assert_eq!(
            c.classify(phased(phase::ENDED, 0), 31 * MS),
            Source::Trackpad
        );
        for (i, m) in [momentum::BEGIN, momentum::CONTINUE, momentum::END]
            .into_iter()
            .enumerate()
        {
            let t = (500 + 400 * i as u64) * MS;
            assert_eq!(c.classify(phased(phase::NONE, m), t), Source::Trackpad);
        }
    }

    #[test]
    fn lifting_a_finger_mid_scroll_keeps_trackpad() {
        let mut c = Classifier::default();
        c.observe_touches(2, 0);
        assert_eq!(c.classify(phased(phase::BEGAN, 0), MS), Source::Trackpad);
        c.observe_touches(1, 400 * MS);
        assert_eq!(
            c.classify(phased(phase::CHANGED, 0), 900 * MS),
            Source::Trackpad
        );
    }

    #[test]
    fn magic_mouse_one_finger_is_mouse_through_momentum() {
        let mut c = Classifier::default();
        c.observe_touches(1, 0);
        assert_eq!(c.classify(phased(phase::BEGAN, 0), 5 * MS), Source::Mouse);
        assert_eq!(
            c.classify(phased(phase::CHANGED, 0), 10 * MS),
            Source::Mouse
        );
        c.observe_touches(0, 20 * MS);
        assert_eq!(
            c.classify(phased(phase::NONE, momentum::BEGIN), 25 * MS),
            Source::Mouse
        );
        assert_eq!(
            c.classify(phased(phase::NONE, momentum::CONTINUE), 30 * MS),
            Source::Mouse
        );
    }

    #[test]
    fn stale_touches_do_not_make_a_trackpad() {
        let mut c = Classifier::default();
        c.observe_touches(2, 0);
        c.observe_touches(0, 5 * MS);
        let t = 5 * MS + TOUCH_WINDOW_NS + 1;
        assert_eq!(c.classify(phased(phase::BEGAN, 0), t), Source::Mouse);
    }

    #[test]
    fn touches_inside_window_count() {
        let mut c = Classifier::default();
        c.observe_touches(2, 0);
        c.observe_touches(0, 0);
        assert_eq!(
            c.classify(phased(phase::BEGAN, 0), TOUCH_WINDOW_NS),
            Source::Trackpad
        );
    }

    #[test]
    fn each_gesture_is_decided_afresh() {
        let mut c = Classifier::default();
        assert_eq!(c.classify(phased(phase::BEGAN, 0), 0), Source::Mouse);
        c.observe_touches(2, 100 * MS);
        assert_eq!(
            c.classify(phased(phase::MAY_BEGIN, 0), 101 * MS),
            Source::Trackpad
        );
        assert_eq!(
            c.classify(phased(phase::BEGAN, 0), 102 * MS),
            Source::Trackpad
        );
        c.observe_touches(0, 110 * MS);
        assert_eq!(
            c.classify(phased(phase::BEGAN, 0), 2_000 * MS),
            Source::Mouse
        );
    }

    #[test]
    fn momentum_without_a_latch_uses_recent_touches() {
        let mut c = Classifier::default();
        c.observe_touches(2, 0);
        c.observe_touches(0, 10 * MS);
        assert_eq!(
            c.classify(phased(phase::NONE, momentum::BEGIN), 20 * MS),
            Source::Trackpad
        );
    }

    #[test]
    fn phaseless_continuous_follows_touches() {
        let mut c = Classifier::default();
        assert_eq!(c.classify(phased(phase::NONE, 0), 0), Source::Mouse);
        c.observe_touches(3, MS);
        assert_eq!(c.classify(phased(phase::NONE, 0), 2 * MS), Source::Trackpad);
    }

    #[test]
    fn cancelled_gesture_keeps_its_latch() {
        let mut c = Classifier::default();
        c.observe_touches(2, 0);
        c.classify(phased(phase::BEGAN, 0), MS);
        c.observe_touches(0, 2 * MS);
        assert_eq!(
            c.classify(phased(phase::CANCELLED, 0), 900 * MS),
            Source::Trackpad
        );
    }

    #[test]
    fn reverse_only_mice_when_enabled_and_natural() {
        for source in [Source::Trackpad, Source::Mouse] {
            for enabled in [false, true] {
                for natural in [false, true] {
                    let expected = source == Source::Mouse && enabled && natural;
                    assert_eq!(should_reverse(source, enabled, natural), expected);
                }
            }
        }
    }

    #[test]
    fn reversal_negates_both_axes_of_every_field() {
        let d = ScrollDeltas {
            delta: [3, -1],
            fixed: [2.5, -0.75],
            point: [30.0, -9.25],
        };
        let r = d.reversed();
        assert_eq!(r.delta, [-3, 1]);
        assert_eq!(r.fixed, [-2.5, 0.75]);
        assert_eq!(r.point, [-30.0, 9.25]);
        assert_eq!(r.reversed(), d);
    }

    #[test]
    fn reversal_keeps_zero_deltas_zero() {
        let r = ScrollDeltas::default().reversed();
        assert_eq!(r.delta, [0, 0]);
        assert!(r.fixed.iter().chain(&r.point).all(|v| *v == 0.0));
    }
}
