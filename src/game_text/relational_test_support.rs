//! Bardwidth 0.20.0 | Fixed recorded evidence for relational interface checks.

use super::{GameGenre, HudLine};

#[derive(serde::Deserialize)]
pub(super) struct RecordedLine {
    text: String,
    bounds: [i32; 4],
}

#[derive(serde::Deserialize)]
pub(super) struct Pass {
    pub(super) kind: String,
    pub(super) lines: Vec<RecordedLine>,
}

#[derive(serde::Deserialize)]
pub(super) struct Case {
    pub(super) id: String,
    pub(super) genre: GameGenre,
    pub(super) expected: String,
    pub(super) baseline_prediction: String,
    roles: Vec<String>,
    pub(super) full_lines: Vec<RecordedLine>,
    pub(super) detail_lines: Vec<RecordedLine>,
    pub(super) passes: Vec<Pass>,
}

impl Case {
    pub(super) fn has_role(&self, role: &str) -> bool {
        self.roles.iter().any(|value| value == role)
    }
}

#[derive(serde::Deserialize)]
pub(super) struct Fixture {
    pub(super) cases: Vec<Case>,
}

pub(super) fn fixture() -> Fixture {
    serde_json::from_str(include_str!(
        "../../tests/gameplay/relational-layout-fixtures-0.20.0.json"
    ))
    .unwrap()
}

pub(super) fn input(lines: &[RecordedLine]) -> Vec<HudLine> {
    lines
        .iter()
        .map(|line| HudLine::new(&line.text, line.bounds).unwrap())
        .collect()
}

pub(super) fn reading(case: &Case) -> super::HudText {
    let lines = input(&case.full_lines);
    let details = input(&case.detail_lines);
    let veto = case
        .passes
        .iter()
        .filter(|pass| pass.kind.starts_with("context/"))
        .any(|pass| super::planning::other_turn(&input(&pass.lines)));
    match super::classify_with_capture_veto(case.genre, &lines, &details, veto) {
        super::HudText::Scene(super::Situation::Planning) if veto => super::HudText::Unknown,
        text => text,
    }
}
