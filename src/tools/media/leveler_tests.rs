use std::f64::consts::TAU;

use super::*;

const RATE: u32 = 48_000;

fn tone(levels: &[(f64, f64)]) -> Vec<f32> {
    let mut out = Vec::new();
    let mut index = 0usize;
    for &(seconds, amplitude) in levels {
        let frames = (seconds * f64::from(RATE)) as usize;
        for _ in 0..frames {
            let value = (amplitude * (TAU * 997.0 * index as f64 / f64::from(RATE)).sin()) as f32;
            out.extend_from_slice(&[value, value]);
            index += 1;
        }
    }
    out
}

fn settings() -> Settings {
    Settings {
        target: -16.0,
        range: 11.0,
    }
}

fn gains(levels: &[(f64, f64)]) -> (Analysis, Plan) {
    let analysis = analyze_samples(&tone(levels), 2, RATE).unwrap();
    let plan = plan(&analysis, &settings());
    (analysis, plan)
}

fn at(plan: &Plan, seconds: f64) -> f64 {
    plan.gains_db[(seconds * 10.0) as usize]
}

#[test]
fn a_steady_tone_gets_one_gain_that_reaches_the_target() {
    let (analysis, plan) = gains(&[(20.0, 0.1)]);
    assert_eq!(analysis.frame, 4_800);
    assert_eq!(plan.gains_db.len(), 200);
    assert!(!plan.faded_in);
    for &gain in &plan.gains_db {
        assert!((gain - 4.0).abs() < 0.1, "{gain}");
    }
}

#[test]
fn a_long_quiet_stretch_is_lifted_to_the_bottom_of_the_range() {
    let (_, plan) = gains(&[(20.0, 0.1), (20.0, 0.0316)]);
    assert!((at(&plan, 5.0) - 4.0).abs() < 0.1);
    let quiet = at(&plan, 35.0);
    assert!((quiet - (-21.5 + 30.0)).abs() < 0.2, "{quiet}");
}

#[test]
fn a_loud_stretch_is_pulled_under_the_top_of_the_range() {
    let (_, plan) = gains(&[(30.0, 0.0316), (3.0, 0.5), (27.0, 0.0316)]);
    let loud = at(&plan, 31.5);
    assert!(loud + 20.0 * 0.5f64.log10() <= -10.0, "{loud}");
}

#[test]
fn a_dip_below_the_relative_gate_keeps_the_gain_it_had() {
    let (_, plan) = gains(&[(20.0, 0.1), (6.0, 0.005), (20.0, 0.1)]);
    let before = at(&plan, 10.0);
    let inside = at(&plan, 23.0);
    assert!(inside - before < 6.0, "{before} {inside}");
    assert!(inside - before > 1.0, "{before} {inside}");
}

#[test]
fn a_silent_opening_fades_the_gain_in_from_unity() {
    let (_, plan) = gains(&[(5.0, 0.0), (35.0, 0.01)]);
    assert!(plan.faded_in);
    let early = at(&plan, 6.0);
    let later = at(&plan, 16.0);
    assert!(early < 2.0, "{early}");
    assert!((later - early - 5.0).abs() < 0.2, "{early} {later}");
}

#[test]
fn silence_holds_the_last_gain() {
    let (_, plan) = gains(&[(15.0, 0.1), (8.0, 0.0), (15.0, 0.1)]);
    let held = at(&plan, 18.0);
    assert!((held - at(&plan, 21.0)).abs() < 0.01, "{held}");
    assert!((held - at(&plan, 10.0)).abs() < 6.0, "{held}");
}

#[test]
fn relative_gates_sit_ten_lu_under_the_gated_mean() {
    let energy = vec![1.0; 12];
    let gates = relative_gates(&energy);
    assert!(gates[2].is_none());
    let gate = gates[11].unwrap();
    assert!((gate - (-0.691 - 10.0)).abs() < 1e-9, "{gate}");
    assert!(relative_gates(&[0.0; 8]).iter().all(Option::is_none));
}

#[test]
fn the_leveler_interpolates_between_frame_gains() {
    let mut stage = Leveler::new(&[0.0, 20.0], 10, 1);
    let mut out = Vec::new();
    stage.push(&[1.0; 20], &mut out).unwrap();
    assert!((out[0] - 1.0).abs() < 1e-6);
    assert!((out[19] - 10.0).abs() < 1e-4);
    assert!(out.windows(2).all(|pair| pair[1] >= pair[0]));
    let mid = f64::from(out[10]);
    assert!(mid > 3.0 && mid < 4.0, "{mid}");
}

#[test]
fn nothing_to_plan_for_empty_audio() {
    let analysis = analyze_samples(&[], 2, RATE).unwrap();
    assert_eq!(plan(&analysis, &settings()).gains_db, Vec::<f64>::new());
}
