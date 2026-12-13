#[cfg(test)]
use std::f64::consts::FRAC_PI_2;

use xilem::kurbo::{Point, Vec2};
use xilem::masonry::core::PointerInfo;

use crate::app::TouchMode;

use super::PointerAreaAction;

#[derive(Clone, Copy)]
pub(super) struct Finger {
    pub pointer: PointerInfo,
    pub at: Point,
    pub pressure: f64,
}

#[derive(Default)]
pub(super) enum Touch {
    #[default]
    Idle,
    One(Finger, TouchMode),
    Two([Finger; 2]),
}

impl Touch {
    pub(super) fn active(&self) -> bool {
        !matches!(self, Self::Idle)
    }

    pub(super) fn press(&mut self, finger: Finger, mode: TouchMode) -> Option<PointerAreaAction> {
        if !finger.at.is_finite() || mode == TouchMode::Ignore {
            return None;
        }
        match *self {
            Self::Idle => {
                *self = Self::One(finger, mode);
                (mode == TouchMode::Draw).then_some(PointerAreaAction::TouchPressed {
                    point: finger.at,
                    pressure: finger.pressure,
                })
            }
            Self::One(first, previous_mode) if first.pointer != finger.pointer => {
                *self = Self::Two([first, finger]);
                (previous_mode == TouchMode::Draw).then_some(PointerAreaAction::Cancelled)
            }
            _ => None,
        }
    }

    pub(super) fn motion(&mut self, finger: Finger) -> Option<PointerAreaAction> {
        if !finger.at.is_finite() {
            return None;
        }
        match self {
            Self::One(previous, mode) if previous.pointer == finger.pointer => {
                let anchor = previous.at;
                *previous = finger;
                Some(if *mode == TouchMode::Draw {
                    PointerAreaAction::Moved {
                        point: finger.at,
                        pressure: finger.pressure,
                    }
                } else {
                    PointerAreaAction::Navigate {
                        anchor,
                        delta: finger.at - anchor,
                        factor: 1.,
                        radians: 0.,
                    }
                })
            }
            Self::Two(pair) => {
                let index = pair.iter().position(|f| f.pointer == finger.pointer)?;
                let before = *pair;
                pair[index] = finger;
                Some(navigate(before, *pair))
            }
            _ => None,
        }
    }

    pub(super) fn end(&mut self, up: Option<Finger>) -> Option<PointerAreaAction> {
        // Masonry cancels capture on any up. End the entire gesture so a finger
        // that remains down can only move or lift, never start drawing.
        let Self::One(previous, TouchMode::Draw) = std::mem::take(self) else {
            return None;
        };
        Some(match up {
            Some(finger) if finger.pointer == previous.pointer && finger.at.is_finite() => {
                PointerAreaAction::Released {
                    point: finger.at,
                    pressure: previous.pressure,
                }
            }
            _ => PointerAreaAction::Cancelled,
        })
    }
}

fn navigate(before: [Finger; 2], after: [Finger; 2]) -> PointerAreaAction {
    let [a, b] = before.map(|finger| finger.at);
    let [c, d] = after.map(|finger| finger.at);
    let anchor = a.midpoint(b);
    let old = b - a;
    let new = d - c;
    let (factor, radians) = if old.hypot() >= 2. && new.hypot() >= 2. {
        (
            (new.hypot() / old.hypot()).clamp(0.25, 4.),
            old.cross(new).atan2(old.dot(new)),
        )
    } else {
        (1., 0.)
    };
    let delta: Vec2 = c.midpoint(d) - anchor;
    PointerAreaAction::Navigate {
        anchor,
        delta,
        factor,
        radians,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use xilem::masonry::core::{PointerId, pointer::PointerType};

    fn finger(id: u64, at: (f64, f64)) -> Finger {
        Finger {
            pointer: PointerInfo {
                pointer_id: PointerId::new(id),
                pointer_type: PointerType::Touch,
                persistent_device_id: None,
            },
            at: at.into(),
            pressure: 0.75,
        }
    }

    #[test]
    fn second_touch_cancels_drawing_and_either_up_ends_the_drag() {
        let mut touch = Touch::default();
        let first = finger(2, (0., 0.));
        let second = finger(3, (10., 0.));
        assert!(matches!(
            touch.press(first, TouchMode::Draw),
            Some(PointerAreaAction::TouchPressed { .. })
        ));
        assert!(matches!(
            touch.press(second, TouchMode::Draw),
            Some(PointerAreaAction::Cancelled)
        ));
        let Some(PointerAreaAction::Navigate {
            anchor,
            delta,
            factor,
            radians,
        }) = touch.motion(finger(3, (0., 20.)))
        else {
            panic!("two finger transform expected");
        };
        assert_eq!(anchor, Point::new(5., 0.));
        assert_eq!(delta, Vec2::new(-5., 10.));
        assert_eq!(factor, 2.);
        assert!((radians - FRAC_PI_2).abs() < 1e-10);
        assert!(touch.end(Some(second)).is_none());
        assert!(touch.motion(first).is_none());
        assert!(touch.end(Some(first)).is_none());
    }

    #[test]
    fn navigation_and_ignore_never_generate_ink() {
        let mut touch = Touch::default();
        let first = finger(2, (5., 8.));
        assert!(touch.press(first, TouchMode::Ignore).is_none());
        assert!(!touch.active());
        assert!(touch.press(first, TouchMode::Navigate).is_none());
        let Some(PointerAreaAction::Navigate { delta, .. }) = touch.motion(finger(2, (10., 11.)))
        else {
            panic!("single finger pan expected")
        };
        assert_eq!(delta, Vec2::new(5., 3.));
        assert!(touch.end(Some(first)).is_none());
    }
}
