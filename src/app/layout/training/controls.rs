//! Per-drill control groups for the Training right sidebar.
//! Extracted from `shell.rs` so each drill's parameter controls stay compact
//! and easy to read.

use xilem::{
    WidgetView,
    masonry::{layout::AsUnit, properties::types::CrossAxisAlignment},
    style::Style,
    view::flex_col,
};

use crate::{
    app::{
        App,
        training::{
            DrillState, Practice,
            drills::{
                boxes::{BoxPreset, Perspective, VpGuide},
                brush_control::{RibbonProfile, StrokeLength},
                contours::{ContourShape, ContourType},
                ellipses::{EllipsePreset, Foreshortening},
                gesture::{GestureStyle, PoseEnergy},
                head_landmarks::{HeadDetail, HeadStyle, LoomisStep, TiltRange},
                lines::{LineDensity, LinePattern},
                negative_space::{GridHint, NegSubject},
                shadows::{LightRig, ShadowStyle, ShadowSubject},
                values::{ValueComp, ValueSteps},
            },
        },
    },
    text::training as copy,
};

use super::widgets::{labeled_control, segmented, switch_row};

fn edit_drill(app: &mut App, f: impl FnOnce(&mut DrillState)) {
    if let Some(p) = &mut app.training.practice {
        p.edit_drill(f);
        app.mark_chrome_dirty();
    }
}

pub(super) fn drill_controls(p: &Practice) -> impl WidgetView<App> + use<> {
    match p.drill.as_ref() {
        DrillState::Boxes { settings, .. } => {
            let s = *settings;
            flex_col((
                labeled_control(
                    copy::DRILL_BOXES_PRESET,
                    flex_col((
                        segmented(
                            vec![
                                (copy::DRILL_BOXES_CUBE, BoxPreset::SingleCube),
                                (copy::DRILL_BOXES_TORSO, BoxPreset::TorsoPair),
                                (copy::DRILL_BOXES_HEAD, BoxPreset::HeadBlock),
                            ],
                            s.preset,
                            |a, preset| {
                                edit_drill(a, |d| {
                                    if let DrillState::Boxes { settings, .. } = d {
                                        settings.preset = preset;
                                    }
                                });
                            },
                        ),
                        segmented(
                            vec![
                                (copy::DRILL_BOXES_BUST, BoxPreset::Bust),
                                (copy::DRILL_BOXES_LIMB, BoxPreset::BoxLimb),
                                (copy::DRILL_BOXES_STACK, BoxPreset::RotatedStack),
                                (copy::DRILL_BOXES_CLUSTER, BoxPreset::Cluster),
                            ],
                            s.preset,
                            |a, preset| {
                                edit_drill(a, |d| {
                                    if let DrillState::Boxes { settings, .. } = d {
                                        settings.preset = preset;
                                    }
                                });
                            },
                        ),
                    ))
                    .cross_axis_alignment(CrossAxisAlignment::Stretch)
                    .gap(4.px()),
                ),
                labeled_control(
                    copy::DRILL_BOXES_PERSP,
                    segmented(
                        vec![
                            (copy::DRILL_BOXES_MILD, Perspective::Mild),
                            (copy::DRILL_BOXES_STANDARD, Perspective::Standard),
                            (copy::DRILL_BOXES_DRAMATIC, Perspective::Dramatic),
                        ],
                        s.perspective,
                        |a, perspective| {
                            edit_drill(a, |d| {
                                if let DrillState::Boxes { settings, .. } = d {
                                    settings.perspective = perspective;
                                }
                            });
                        },
                    ),
                ),
                labeled_control(
                    copy::DRILL_BOXES_VP,
                    segmented(
                        vec![
                            (copy::DRILL_BOXES_VP_OFF, VpGuide::Off),
                            (copy::DRILL_BOXES_VP_HORIZON, VpGuide::Horizon),
                            (copy::DRILL_BOXES_VP_RAYS, VpGuide::FullRays),
                        ],
                        s.vp_guide,
                        |a, vp_guide| {
                            edit_drill(a, |d| {
                                if let DrillState::Boxes { settings, .. } = d {
                                    settings.vp_guide = vp_guide;
                                }
                            });
                        },
                    ),
                ),
                switch_row(copy::DRILL_BOXES_XRAY, s.xray, |a| {
                    edit_drill(a, |d| {
                        if let DrillState::Boxes { settings, .. } = d {
                            settings.xray = !settings.xray;
                        }
                    });
                }),
                switch_row(copy::DRILL_BOXES_LEVEL, s.level_horizon, |a| {
                    edit_drill(a, |d| {
                        if let DrillState::Boxes { settings, .. } = d {
                            settings.level_horizon = !settings.level_horizon;
                        }
                    });
                }),
            ))
            .cross_axis_alignment(CrossAxisAlignment::Stretch)
            .gap(7.px())
            .boxed()
        }
        DrillState::HeadLandmarks { settings, .. } => {
            let s = *settings;
            flex_col((
                labeled_control(
                    copy::DRILL_HEAD_STYLE,
                    segmented(
                        vec![
                            (copy::DRILL_HEAD_STANDARD, HeadStyle::Standard),
                            (copy::DRILL_HEAD_STYLIZED, HeadStyle::Stylized),
                            (copy::DRILL_HEAD_VARIED, HeadStyle::Varied),
                        ],
                        s.style,
                        |a, style| {
                            edit_drill(a, |d| {
                                if let DrillState::HeadLandmarks { settings, .. } = d {
                                    settings.style = style;
                                }
                            });
                        },
                    ),
                ),
                labeled_control(
                    copy::DRILL_HEAD_TILT,
                    segmented(
                        vec![
                            (copy::DRILL_HEAD_GENTLE, TiltRange::Gentle),
                            (copy::DRILL_HEAD_DYNAMIC, TiltRange::Dynamic),
                        ],
                        s.tilt,
                        |a, tilt| {
                            edit_drill(a, |d| {
                                if let DrillState::HeadLandmarks { settings, .. } = d {
                                    settings.tilt = tilt;
                                }
                            });
                        },
                    ),
                ),
                labeled_control(
                    copy::DRILL_HEAD_DETAIL,
                    segmented(
                        vec![
                            (copy::DRILL_HEAD_LOOMIS, HeadDetail::Loomis),
                            (copy::DRILL_HEAD_PLANES, HeadDetail::Planes),
                        ],
                        s.detail,
                        |a, detail| {
                            edit_drill(a, |d| {
                                if let DrillState::HeadLandmarks { settings, .. } = d {
                                    settings.detail = detail;
                                }
                            });
                        },
                    ),
                ),
                labeled_control(
                    copy::DRILL_HEAD_STEP,
                    segmented(
                        vec![
                            (copy::DRILL_HEAD_STEP_SPHERE, LoomisStep::Sphere),
                            (copy::DRILL_HEAD_STEP_SLICE, LoomisStep::Slice),
                            (copy::DRILL_HEAD_STEP_BROW, LoomisStep::Brow),
                            (copy::DRILL_HEAD_STEP_JAW, LoomisStep::Jaw),
                            (copy::DRILL_HEAD_STEP_FULL, LoomisStep::Full),
                        ],
                        s.step,
                        |a, step| {
                            edit_drill(a, |d| {
                                if let DrillState::HeadLandmarks { settings, .. } = d {
                                    settings.step = step;
                                }
                            });
                        },
                    ),
                ),
                switch_row(copy::DRILL_HEAD_NECK, s.show_neck, |a| {
                    edit_drill(a, |d| {
                        if let DrillState::HeadLandmarks { settings, .. } = d {
                            settings.show_neck = !settings.show_neck;
                        }
                    });
                }),
            ))
            .cross_axis_alignment(CrossAxisAlignment::Stretch)
            .gap(7.px())
            .boxed()
        }
        DrillState::Ellipses { settings, .. } => {
            let s = *settings;
            flex_col((
                labeled_control(
                    copy::DRILL_ELLIPSES_PRESET,
                    segmented(
                        vec![
                            (copy::DRILL_ELLIPSES_QUAD, EllipsePreset::InQuad),
                            (copy::DRILL_ELLIPSES_CYLINDER, EllipsePreset::Cylinder),
                            (copy::DRILL_ELLIPSES_LIMB, EllipsePreset::BentLimb),
                        ],
                        s.preset,
                        |a, preset| {
                            edit_drill(a, |d| {
                                if let DrillState::Ellipses { settings, .. } = d {
                                    settings.preset = preset;
                                }
                            });
                        },
                    ),
                ),
                labeled_control(
                    copy::DRILL_ELLIPSES_FORESHORT,
                    segmented(
                        vec![
                            (copy::DRILL_ELLIPSES_MIXED, Foreshortening::Mixed),
                            (copy::DRILL_ELLIPSES_EXTREME, Foreshortening::Extreme),
                        ],
                        s.foreshortening,
                        |a, f| {
                            edit_drill(a, |d| {
                                if let DrillState::Ellipses { settings, .. } = d {
                                    settings.foreshortening = f;
                                }
                            });
                        },
                    ),
                ),
                switch_row(copy::DRILL_ELLIPSES_AXIS, s.show_minor_axis, |a| {
                    edit_drill(a, |d| {
                        if let DrillState::Ellipses { settings, .. } = d {
                            settings.show_minor_axis = !settings.show_minor_axis;
                        }
                    });
                }),
            ))
            .cross_axis_alignment(CrossAxisAlignment::Stretch)
            .gap(7.px())
            .boxed()
        }
        DrillState::Shadows { settings, .. } => {
            let s = *settings;
            flex_col((
                labeled_control(
                    copy::DRILL_SHADOWS_SUBJECT,
                    segmented(
                        vec![
                            (copy::DRILL_SHADOWS_BOX, ShadowSubject::Box),
                            (copy::DRILL_SHADOWS_SPHERE, ShadowSubject::Sphere),
                            (copy::DRILL_SHADOWS_CYLINDER, ShadowSubject::Cylinder),
                            (copy::DRILL_SHADOWS_CLUSTER, ShadowSubject::Cluster),
                        ],
                        s.subject,
                        |a, subject| {
                            edit_drill(a, |d| {
                                if let DrillState::Shadows { settings, .. } = d {
                                    settings.subject = subject;
                                }
                            });
                        },
                    ),
                ),
                labeled_control(
                    copy::DRILL_SHADOWS_RIG,
                    segmented(
                        vec![
                            (copy::DRILL_SHADOWS_3Q, LightRig::FrontThreeQuarter),
                            (copy::DRILL_SHADOWS_DRAMATIC, LightRig::Dramatic),
                            (copy::DRILL_SHADOWS_FREE, LightRig::Free),
                        ],
                        s.rig,
                        |a, rig| {
                            edit_drill(a, |d| {
                                if let DrillState::Shadows { settings, .. } = d {
                                    settings.rig = rig;
                                }
                            });
                        },
                    ),
                ),
                labeled_control(
                    copy::DRILL_SHADOWS_STYLE,
                    segmented(
                        vec![
                            (copy::DRILL_SHADOWS_2V, ShadowStyle::TwoValue),
                            (copy::DRILL_SHADOWS_3V, ShadowStyle::ThreeValue),
                        ],
                        s.style,
                        |a, style| {
                            edit_drill(a, |d| {
                                if let DrillState::Shadows { settings, .. } = d {
                                    settings.style = style;
                                }
                            });
                        },
                    ),
                ),
            ))
            .cross_axis_alignment(CrossAxisAlignment::Stretch)
            .gap(7.px())
            .boxed()
        }
        DrillState::Values { settings, .. } => {
            let s = *settings;
            flex_col((
                labeled_control(
                    copy::DRILL_VALUES_STEPS,
                    segmented(
                        vec![
                            (copy::DRILL_VALUES_2, ValueSteps::Two),
                            (copy::DRILL_VALUES_3, ValueSteps::Three),
                            (copy::DRILL_VALUES_5, ValueSteps::Five),
                        ],
                        s.steps,
                        |a, steps| {
                            edit_drill(a, |d| {
                                if let DrillState::Values { settings, .. } = d {
                                    settings.steps = steps;
                                }
                            });
                        },
                    ),
                ),
                labeled_control(
                    copy::DRILL_VALUES_COMP,
                    segmented(
                        vec![
                            (copy::DRILL_VALUES_PRIMITIVES, ValueComp::Primitives),
                            (copy::DRILL_VALUES_BUST, ValueComp::FacetedBust),
                            (copy::DRILL_VALUES_ABSTRACT, ValueComp::AbstractShapes),
                        ],
                        s.comp,
                        |a, comp| {
                            edit_drill(a, |d| {
                                if let DrillState::Values { settings, .. } = d {
                                    settings.comp = comp;
                                }
                            });
                        },
                    ),
                ),
            ))
            .cross_axis_alignment(CrossAxisAlignment::Stretch)
            .gap(7.px())
            .boxed()
        }
        DrillState::Lines { settings, .. } => {
            let s = *settings;
            flex_col((
                labeled_control(
                    copy::DRILL_LINES_PATTERN,
                    segmented(
                        vec![
                            (copy::DRILL_LINES_DOTS, LinePattern::DotPairs),
                            (copy::DRILL_LINES_ARCS, LinePattern::CurveArcs),
                            (copy::DRILL_LINES_SUPER, LinePattern::Superimposed),
                            (copy::DRILL_LINES_PLANES, LinePattern::ParallelPlanes),
                        ],
                        s.pattern,
                        |a, pattern| {
                            edit_drill(a, |d| {
                                if let DrillState::Lines { settings, .. } = d {
                                    settings.pattern = pattern;
                                }
                            });
                        },
                    ),
                ),
                labeled_control(
                    copy::DRILL_LINES_DENSITY,
                    segmented(
                        vec![
                            (copy::DRILL_LINES_LIGHT, LineDensity::Light),
                            (copy::DRILL_LINES_DENSE, LineDensity::Dense),
                        ],
                        s.density,
                        |a, density| {
                            edit_drill(a, |d| {
                                if let DrillState::Lines { settings, .. } = d {
                                    settings.density = density;
                                }
                            });
                        },
                    ),
                ),
            ))
            .cross_axis_alignment(CrossAxisAlignment::Stretch)
            .gap(7.px())
            .boxed()
        }
        DrillState::Contours { settings, .. } => {
            let s = *settings;
            flex_col((
                labeled_control(
                    copy::DRILL_CONTOURS_SHAPE,
                    segmented(
                        vec![
                            (copy::DRILL_CONTOURS_TUBE, ContourShape::Tube),
                            (copy::DRILL_CONTOURS_BEAN, ContourShape::Bean),
                            (copy::DRILL_CONTOURS_RIBBON, ContourShape::Ribbon),
                        ],
                        s.shape,
                        |a, shape| {
                            edit_drill(a, |d| {
                                if let DrillState::Contours { settings, .. } = d {
                                    settings.shape = shape;
                                }
                            });
                        },
                    ),
                ),
                labeled_control(
                    copy::DRILL_CONTOURS_TYPE,
                    segmented(
                        vec![
                            (copy::DRILL_CONTOURS_RINGS, ContourType::Rings),
                            (copy::DRILL_CONTOURS_SPINE, ContourType::SpineAndRings),
                            (copy::DRILL_CONTOURS_MESH, ContourType::Mesh),
                        ],
                        s.contour,
                        |a, contour| {
                            edit_drill(a, |d| {
                                if let DrillState::Contours { settings, .. } = d {
                                    settings.contour = contour;
                                }
                            });
                        },
                    ),
                ),
                switch_row(copy::DRILL_CONTOURS_TWIST, s.dynamic_twist, |a| {
                    edit_drill(a, |d| {
                        if let DrillState::Contours { settings, .. } = d {
                            settings.dynamic_twist = !settings.dynamic_twist;
                        }
                    });
                }),
            ))
            .cross_axis_alignment(CrossAxisAlignment::Stretch)
            .gap(7.px())
            .boxed()
        }
        DrillState::NegativeSpace { settings, .. } => {
            let s = *settings;
            flex_col((
                labeled_control(
                    copy::DRILL_NEG_SUBJECT,
                    segmented(
                        vec![
                            (copy::DRILL_NEG_ANGULAR, NegSubject::AngularCutouts),
                            (copy::DRILL_NEG_VESSEL, NegSubject::VesselProfile),
                            (copy::DRILL_NEG_GAPS, NegSubject::GapCluster),
                        ],
                        s.subject,
                        |a, subject| {
                            edit_drill(a, |d| {
                                if let DrillState::NegativeSpace { settings, .. } = d {
                                    settings.subject = subject;
                                }
                            });
                        },
                    ),
                ),
                labeled_control(
                    copy::DRILL_NEG_GRID,
                    segmented(
                        vec![
                            (copy::DRILL_NEG_GRID_OFF, GridHint::Off),
                            (copy::DRILL_NEG_GRID_HALVES, GridHint::Halves),
                            (copy::DRILL_NEG_GRID_THIRDS, GridHint::Thirds),
                        ],
                        s.grid,
                        |a, grid| {
                            edit_drill(a, |d| {
                                if let DrillState::NegativeSpace { settings, .. } = d {
                                    settings.grid = grid;
                                }
                            });
                        },
                    ),
                ),
                switch_row(copy::DRILL_NEG_INVERT, s.negative_only, |a| {
                    edit_drill(a, |d| {
                        if let DrillState::NegativeSpace { settings, .. } = d {
                            settings.negative_only = !settings.negative_only;
                        }
                    });
                }),
            ))
            .cross_axis_alignment(CrossAxisAlignment::Stretch)
            .gap(7.px())
            .boxed()
        }
        DrillState::Gesture { settings, .. } => {
            let s = *settings;
            flex_col((
                labeled_control(
                    copy::DRILL_GESTURE_STYLE,
                    segmented(
                        vec![
                            (copy::DRILL_GESTURE_STICK, GestureStyle::StickFlow),
                            (copy::DRILL_GESTURE_MASSES, GestureStyle::Masses),
                        ],
                        s.style,
                        |a, style| {
                            edit_drill(a, |d| {
                                if let DrillState::Gesture { settings, .. } = d {
                                    settings.style = style;
                                }
                            });
                        },
                    ),
                ),
                labeled_control(
                    copy::DRILL_GESTURE_ENERGY,
                    segmented(
                        vec![
                            (copy::DRILL_GESTURE_STANDING, PoseEnergy::Standing),
                            (copy::DRILL_GESTURE_DYNAMIC, PoseEnergy::Dynamic),
                        ],
                        s.energy,
                        |a, energy| {
                            edit_drill(a, |d| {
                                if let DrillState::Gesture { settings, .. } = d {
                                    settings.energy = energy;
                                }
                            });
                        },
                    ),
                ),
                switch_row(copy::DRILL_GESTURE_BALANCE, s.show_balance, |a| {
                    edit_drill(a, |d| {
                        if let DrillState::Gesture { settings, .. } = d {
                            settings.show_balance = !settings.show_balance;
                        }
                    });
                }),
            ))
            .cross_axis_alignment(CrossAxisAlignment::Stretch)
            .gap(7.px())
            .boxed()
        }
        DrillState::BrushControl { settings, .. } => {
            let s = *settings;
            flex_col((
                labeled_control(
                    copy::DRILL_BRUSH_PROFILE,
                    segmented(
                        vec![
                            (copy::DRILL_BRUSH_TAPER, RibbonProfile::EntryExitTaper),
                            (copy::DRILL_BRUSH_FLICK, RibbonProfile::FlickTaper),
                            (copy::DRILL_BRUSH_PULSE, RibbonProfile::WeightPulse),
                            (copy::DRILL_BRUSH_RAMP, RibbonProfile::ValueRamp),
                        ],
                        s.profile,
                        |a, profile| {
                            edit_drill(a, |d| {
                                if let DrillState::BrushControl { settings, .. } = d {
                                    settings.profile = profile;
                                }
                            });
                        },
                    ),
                ),
                labeled_control(
                    copy::DRILL_BRUSH_LENGTH,
                    segmented(
                        vec![
                            (copy::DRILL_BRUSH_SHORT, StrokeLength::Short),
                            (copy::DRILL_BRUSH_LONG, StrokeLength::Long),
                        ],
                        s.length,
                        |a, length| {
                            edit_drill(a, |d| {
                                if let DrillState::BrushControl { settings, .. } = d {
                                    settings.length = length;
                                }
                            });
                        },
                    ),
                ),
            ))
            .cross_axis_alignment(CrossAxisAlignment::Stretch)
            .gap(7.px())
            .boxed()
        }
    }
}
