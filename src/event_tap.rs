//! The scroll event tap: creation, status, field rewriting.
//!
//! One active tap sees both scroll-wheel and gesture events. Gesture events
//! only feed touch counts to the classifier and always pass through.

use std::ffi::c_void;
use std::ptr::NonNull;
use std::time::Instant;

use objc2::rc::autoreleasepool;
use objc2_app_kit::{NSEvent, NSTouchPhase};
use objc2_core_foundation::{
    kCFRunLoopCommonModes, CFMachPort, CFRetained, CFRunLoop, CFRunLoopSource,
};
use objc2_core_graphics::{
    CGEvent, CGEventField, CGEventTapLocation, CGEventTapOptions, CGEventTapPlacement,
    CGEventTapProxy, CGEventType,
};

use crate::classify::{self, Classifier, ScrollDeltas, ScrollSample};
use crate::settings;

/// NSEventTypeGesture: raw touch frames from trackpads. Not in CGEventType.
const GESTURE: CGEventType = CGEventType(29);

struct TapContext {
    epoch: Instant,
    classifier: Classifier,
    last_touches: usize,
}

pub struct EventTap {
    port: CFRetained<CFMachPort>,
    source: CFRetained<CFRunLoopSource>,
    ctx: *mut TapContext,
}

impl EventTap {
    /// Creates the tap on the main run loop. Fails without Accessibility.
    pub fn install() -> Option<Self> {
        let mask = (1u64 << CGEventType::ScrollWheel.0) | (1u64 << GESTURE.0);
        let ctx = Box::into_raw(Box::new(TapContext {
            epoch: Instant::now(),
            classifier: Classifier::default(),
            last_touches: 0,
        }));
        let port = unsafe {
            CGEvent::tap_create(
                CGEventTapLocation::SessionEventTap,
                CGEventTapPlacement::HeadInsertEventTap,
                CGEventTapOptions::Default,
                mask,
                Some(callback),
                ctx.cast(),
            )
        };
        let source = port
            .as_deref()
            .and_then(|port| CFMachPort::new_run_loop_source(None, Some(port), 0));
        let (Some(port), Some(source), Some(run_loop)) = (port, source, CFRunLoop::main()) else {
            drop(unsafe { Box::from_raw(ctx) });
            return None;
        };
        // Common modes, so scrolling still works while a menu is tracking.
        run_loop.add_source(Some(&source), unsafe { kCFRunLoopCommonModes });
        CGEvent::tap_enable(&port, true);
        debug_log!("event tap installed");
        Some(Self { port, source, ctx })
    }

    /// False once macOS has switched the tap off.
    pub fn is_enabled(&self) -> bool {
        CGEvent::tap_is_enabled(&self.port)
    }
}

impl Drop for EventTap {
    fn drop(&mut self) {
        CGEvent::tap_enable(&self.port, false);
        if let Some(run_loop) = CFRunLoop::main() {
            run_loop.remove_source(Some(&self.source), unsafe { kCFRunLoopCommonModes });
        }
        self.port.invalidate();
        // No callback can run now: it only fires on this (main) thread's run loop.
        drop(unsafe { Box::from_raw(self.ctx) });
        debug_log!("event tap removed");
    }
}

unsafe extern "C-unwind" fn callback(
    _proxy: CGEventTapProxy,
    event_type: CGEventType,
    event: NonNull<CGEvent>,
    user_info: *mut c_void,
) -> *mut CGEvent {
    let ctx = unsafe { &mut *user_info.cast::<TapContext>() };
    let cg_event = unsafe { event.as_ref() };
    match event_type {
        CGEventType::TapDisabledByTimeout | CGEventType::TapDisabledByUserInput => {
            // Leave it off: macOS may have done this because Flipy lost its
            // permission, and forcing it back on can freeze the pointer.
            // Housekeeping in main.rs installs a new tap if it's allowed.
            debug_log!("tap disabled by macOS ({})", event_type.0);
        }
        CGEventType::ScrollWheel => on_scroll(ctx, cg_event),
        GESTURE => on_gesture(ctx, cg_event),
        _ => {}
    }
    event.as_ptr()
}

fn on_gesture(ctx: &mut TapContext, event: &CGEvent) {
    let touches = autoreleasepool(|_| {
        NSEvent::eventWithCGEvent(event)
            .map(|e| {
                e.touchesMatchingPhase_inView(NSTouchPhase::Touching, None)
                    .count()
            })
            .unwrap_or(0)
    });
    let now = elapsed_ns(ctx);
    ctx.classifier.observe_touches(touches, now);
    if touches != ctx.last_touches {
        debug_log!("{:>9.3} touches {}", secs(now), touches);
    }
    ctx.last_touches = touches;
}

fn on_scroll(ctx: &mut TapContext, event: &CGEvent) {
    let int = |field| CGEvent::integer_value_field(Some(event), field);
    let sample = ScrollSample {
        continuous: int(CGEventField::ScrollWheelEventIsContinuous) != 0,
        scroll_phase: int(CGEventField::ScrollWheelEventScrollPhase),
        momentum_phase: int(CGEventField::ScrollWheelEventMomentumPhase),
    };
    let now = elapsed_ns(ctx);
    let source = ctx.classifier.classify(sample, now);
    let reverse = classify::should_reverse(
        source,
        settings::is_enabled(),
        settings::natural_scrolling(),
    );

    // Read everything before writing: setting the integer delta can make
    // macOS recompute the others.
    let before = read_deltas(event);
    if reverse {
        write_deltas(event, before.reversed());
    }
    debug_log!(
        "{:>9.3} scroll cont={} phase={} momentum={} -> {:?} {} | in {} | out {}",
        secs(now),
        sample.continuous as u8,
        sample.scroll_phase,
        sample.momentum_phase,
        source,
        if reverse { "REVERSED" } else { "passed" },
        fmt_deltas(&before),
        fmt_deltas(&read_deltas(event)),
    );
}

const DELTA: [CGEventField; 2] = [
    CGEventField::ScrollWheelEventDeltaAxis1,
    CGEventField::ScrollWheelEventDeltaAxis2,
];
const FIXED: [CGEventField; 2] = [
    CGEventField::ScrollWheelEventFixedPtDeltaAxis1,
    CGEventField::ScrollWheelEventFixedPtDeltaAxis2,
];
const POINT: [CGEventField; 2] = [
    CGEventField::ScrollWheelEventPointDeltaAxis1,
    CGEventField::ScrollWheelEventPointDeltaAxis2,
];

fn read_deltas(event: &CGEvent) -> ScrollDeltas {
    let event = Some(event);
    ScrollDeltas {
        delta: DELTA.map(|f| CGEvent::integer_value_field(event, f)),
        fixed: FIXED.map(|f| CGEvent::double_value_field(event, f)),
        point: POINT.map(|f| CGEvent::double_value_field(event, f)),
    }
}

/// Integer deltas first, then fixed-point, then point deltas, so the more
/// precise values win over anything macOS derived from the integer ones.
fn write_deltas(event: &CGEvent, d: ScrollDeltas) {
    let event = Some(event);
    for (f, v) in DELTA.into_iter().zip(d.delta) {
        CGEvent::set_integer_value_field(event, f, v);
    }
    for (f, v) in FIXED.into_iter().zip(d.fixed) {
        CGEvent::set_double_value_field(event, f, v);
    }
    for (f, v) in POINT.into_iter().zip(d.point) {
        CGEvent::set_double_value_field(event, f, v);
    }
}

fn fmt_deltas(d: &ScrollDeltas) -> String {
    format!(
        "delta=({}, {}) fixed=({:.3}, {:.3}) point=({:.3}, {:.3})",
        d.delta[0], d.delta[1], d.fixed[0], d.fixed[1], d.point[0], d.point[1]
    )
}

fn elapsed_ns(ctx: &TapContext) -> u64 {
    ctx.epoch.elapsed().as_nanos() as u64
}

fn secs(ns: u64) -> f64 {
    ns as f64 / 1e9
}
