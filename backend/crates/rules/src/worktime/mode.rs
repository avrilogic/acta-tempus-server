//! How a person's working time is recorded on a day (specs/012 R4): from the
//! booked entries or with the Stempeluhr. Three timelines decide, each a list
//! of rows "from this day on": the person's own setting, their work-time
//! model's mode, the organisation's default.

use std::collections::HashMap;

use jiff::civil::Date;

use crate::agent::named;

named! {
    pub enum RecordingMode {
        Entries = "entries",
        Clock = "clock",
    }
}

named! {
    pub enum ModeSource {
        Person = "person",
        Model = "model",
        Organisation = "organisation",
        Default = "default",
    }
}

/// A row of a timeline: it applies from this day on.
pub trait Dated {
    fn valid_from(&self) -> Date;
}

#[derive(Clone, Debug, PartialEq)]
pub struct ModeRow {
    pub valid_from: Date,
    pub mode: RecordingMode,
}

/// A person's work-time setting from a day on.
#[derive(Clone, Debug, PartialEq)]
pub struct AssignmentLike {
    pub valid_from: Date,
    pub model_id: Option<String>,
    pub mode: Option<RecordingMode>,
}

impl Dated for ModeRow {
    fn valid_from(&self) -> Date {
        self.valid_from
    }
}

impl Dated for AssignmentLike {
    fn valid_from(&self) -> Date {
        self.valid_from
    }
}

/// The timelines of one person.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ModeTimelines {
    pub assignments: Vec<AssignmentLike>,
    pub organisation: Vec<ModeRow>,
    /// Mode rows per model ID.
    pub models: HashMap<String, Vec<ModeRow>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ResolvedMode {
    pub mode: RecordingMode,
    pub source: ModeSource,
    pub model_id: Option<String>,
}

/// Without any row: organisations created after the rollout record from entries.
pub const DEFAULT_MODE: RecordingMode = RecordingMode::Entries;

/// The latest row on or before the day, in any order of rows; of two from the
/// same day, the later one in the list.
pub fn latest_on<T: Dated>(rows: &[T], day: Date) -> Option<&T> {
    rows.iter().filter(|row| row.valid_from() <= day).max_by_key(|row| row.valid_from())
}

pub fn resolve_mode(day: Date, timelines: &ModeTimelines) -> ResolvedMode {
    let assignment = latest_on(&timelines.assignments, day);
    let model_id = assignment.and_then(|a| a.model_id.clone());
    let own = assignment.and_then(|a| a.mode).map(|mode| (mode, ModeSource::Person));
    let of_model = || {
        let rows = timelines.models.get(model_id.as_ref()?)?;
        latest_on(rows, day).map(|row| (row.mode, ModeSource::Model))
    };
    let of_organisation =
        || latest_on(&timelines.organisation, day).map(|row| (row.mode, ModeSource::Organisation));
    let (mode, source) =
        own.or_else(of_model).or_else(of_organisation).unwrap_or((DEFAULT_MODE, ModeSource::Default));
    ResolvedMode { mode, source, model_id }
}

#[cfg(test)]
mod tests {
    use super::RecordingMode::{Clock, Entries};
    use super::*;
    use crate::leave::fixtures::d;

    fn row(valid_from: &str, mode: RecordingMode) -> ModeRow {
        ModeRow { valid_from: d(valid_from), mode }
    }

    fn timelines(assignments: &[(&str, Option<&str>, Option<RecordingMode>)]) -> ModeTimelines {
        ModeTimelines {
            organisation: vec![row("1970-01-01", Clock), row("2026-12-06", Entries)],
            models: HashMap::from([(
                "wm1".to_owned(),
                vec![row("1970-01-01", Clock), row("2027-03-01", Entries)],
            )]),
            assignments: assignments
                .iter()
                .map(|&(valid_from, model_id, mode)| AssignmentLike {
                    valid_from: d(valid_from),
                    model_id: model_id.map(str::to_owned),
                    mode,
                })
                .collect(),
        }
    }

    #[test]
    fn w10_person_beats_model_beats_organisation_and_nothing_means_entries() {
        let day = d("2026-12-10");
        let resolved = |mode, source, model_id: Option<&str>| ResolvedMode {
            mode,
            source,
            model_id: model_id.map(str::to_owned),
        };
        assert_eq!(resolve_mode(day, &timelines(&[])), resolved(Entries, ModeSource::Organisation, None));
        let in_model = timelines(&[("2026-12-08", Some("wm1"), None)]);
        assert_eq!(resolve_mode(day, &in_model), resolved(Clock, ModeSource::Model, Some("wm1")));
        let own = timelines(&[("2026-12-08", Some("wm1"), Some(Entries))]);
        assert_eq!(resolve_mode(day, &own), resolved(Entries, ModeSource::Person, Some("wm1")));
        assert_eq!(
            resolve_mode(day, &ModeTimelines::default()),
            resolved(Entries, ModeSource::Default, None)
        );
    }

    #[test]
    fn w11_a_model_changes_its_mode_from_1_march_february_stays() {
        let in_model = timelines(&[("2026-12-08", Some("wm1"), None)]);
        assert_eq!(resolve_mode(d("2027-02-28"), &in_model).mode, Clock);
        assert_eq!(resolve_mode(d("2027-03-01"), &in_model).mode, Entries);
    }

    #[test]
    fn w12_rollout_rows_stempeluhr_until_yesterday_entries_from_today() {
        assert_eq!(resolve_mode(d("2026-12-05"), &timelines(&[])).mode, Clock);
        assert_eq!(resolve_mode(d("2026-12-06"), &timelines(&[])).mode, Entries);
        // A person's row before the assignment date does not apply yet.
        let later = timelines(&[("2026-12-20", None, Some(Clock))]);
        assert_eq!(resolve_mode(d("2026-12-19"), &later).mode, Entries);
        assert_eq!(resolve_mode(d("2026-12-20"), &later).mode, Clock);
    }
}
