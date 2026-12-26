//! The values a new contract row starts with (specs/012 R12, FR-018): the
//! work-time model's defaults for a person newly assigned to it, else the
//! current contract row, else the organisation's defaults. Only a proposal:
//! the dialog keeps every field editable.

use jiff::civil::Date;

use super::mode::{AssignmentLike, latest_on};
use crate::agent::named;
use crate::leave::entitlement::ContractPeriod;

named! {
    pub enum DefaultsSource {
        Model = "model",
        Contract = "contract",
        Organisation = "organisation",
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ContractDefaults {
    pub weekly_hours: f64,
    /// `None` = the organisation's working days.
    pub work_days: Option<Vec<i32>>,
    pub leave_days: Option<f64>,
    pub source: DefaultsSource,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ModelDefaultsLike {
    pub id: String,
    pub weekly_hours: Option<f64>,
    pub work_days: Option<Vec<i32>>,
    pub leave_days: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OrgDefaults {
    pub weekly_hours: f64,
    pub leave_days: Option<f64>,
}

pub fn contract_defaults(
    valid_from: Date,
    assignments: &[AssignmentLike],
    models: &[ModelDefaultsLike],
    contracts: &[ContractPeriod],
    org: OrgDefaults,
) -> ContractDefaults {
    let employed = latest_on(contracts, valid_from).filter(|c| c.weekly_hours > 0.0);
    let newly_assigned = latest_on(assignments, valid_from)
        .filter(|a| employed.is_none_or(|c| a.valid_from > c.valid_from))
        .and_then(|a| a.model_id.as_ref());

    if let Some(model) = newly_assigned.and_then(|id| models.iter().find(|m| m.id == *id)) {
        return ContractDefaults {
            weekly_hours: model.weekly_hours.unwrap_or(org.weekly_hours),
            work_days: model.work_days.clone(),
            leave_days: model.leave_days.or(org.leave_days),
            source: DefaultsSource::Model,
        };
    }
    if let Some(contract) = employed {
        return ContractDefaults {
            weekly_hours: contract.weekly_hours,
            work_days: contract.work_days.clone(),
            leave_days: contract.leave_days_per_year,
            source: DefaultsSource::Contract,
        };
    }
    ContractDefaults {
        weekly_hours: org.weekly_hours,
        work_days: None,
        leave_days: org.leave_days,
        source: DefaultsSource::Organisation,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::leave::fixtures::{contract, d};

    #[test]
    fn w16_model_when_newly_assigned_the_current_row_otherwise_the_organisation_else() {
        let models = [ModelDefaultsLike {
            id: "wm1".into(),
            weekly_hours: Some(38.5),
            work_days: Some(vec![1, 2, 3, 4, 5]),
            leave_days: Some(28.0),
        }];
        let org = OrgDefaults { weekly_hours: 40.0, leave_days: Some(30.0) };
        let to_model = |valid_from: &str| AssignmentLike {
            valid_from: d(valid_from),
            model_id: Some("wm1".into()),
            mode: None,
        };
        let assigned = [to_model("2026-12-01")];
        assert_eq!(
            contract_defaults(d("2027-01-01"), &assigned, &models, &[], org),
            ContractDefaults {
                weekly_hours: 38.5,
                work_days: Some(vec![1, 2, 3, 4, 5]),
                leave_days: Some(28.0),
                source: DefaultsSource::Model
            }
        );

        let part_time = [ContractPeriod {
            weekly_hours: 20.0,
            work_days: Some(vec![1, 2, 3]),
            ..contract("2027-01-01", 17.0)
        }];
        assert_eq!(
            contract_defaults(d("2027-06-01"), &assigned, &models, &part_time, org),
            ContractDefaults {
                weekly_hours: 20.0,
                work_days: Some(vec![1, 2, 3]),
                leave_days: Some(17.0),
                source: DefaultsSource::Contract
            }
        );

        let reassigned = [to_model("2026-12-01"), to_model("2027-03-01")];
        assert_eq!(
            contract_defaults(d("2027-06-01"), &reassigned, &models, &part_time, org).source,
            DefaultsSource::Model
        );

        assert_eq!(
            contract_defaults(d("2027-01-01"), &[], &models, &[], org),
            ContractDefaults {
                weekly_hours: 40.0,
                work_days: None,
                leave_days: Some(30.0),
                source: DefaultsSource::Organisation
            }
        );
    }
}
