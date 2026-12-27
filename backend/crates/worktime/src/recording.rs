//! Recording mode and work-time models (specs/012 R4, R11, R12). Modes of the
//! organisation and of people follow the rule for contracts: admins of a team
//! organisation, the owner of a personal one for themselves. Models exist in
//! team organisations and are kept with `settings:manage`.

use std::collections::{HashMap, HashSet};

use acta_accounts::memberships::get_membership;
use acta_leave::leave::contract_period;
use acta_platform::db::{self, DbError};
use acta_platform::events::UserEvent;
use acta_platform::ids::new_id;
use acta_platform::zone::{Midnight, Zone};
use acta_platform::{Actor, App, Error, Result, now_ms};
use acta_rules::i18n::Text;
use acta_rules::permissions::Ability;
use acta_rules::text;
use acta_rules::worktime::contract_defaults::{
    ContractDefaults, ModelDefaultsLike, OrgDefaults, contract_defaults as compute_defaults,
};
use acta_rules::worktime::mode::{RecordingMode, latest_on};
use jiff::civil::Date;

use crate::work_contracts::{
    ContractRow, HOURS, LEAVE_DAYS, check_work_days, load_contracts, may_manage_contract, upsert_row,
    work_days_json,
};
use crate::worktime::{DayMode, Recording, RecordingModeRow, load_recording, mode_on, timelines_for};
use crate::{INVALID, check};

fn org_of(user: &Actor) -> Result<&str> {
    user.org_id.as_deref().ok_or_else(|| Error::forbidden(Text::new("Kein Org-Kontext", "No organisation")))
}

/// The organisation's default: admins, or the owner of a personal organisation.
fn may_manage_default(user: &Actor) -> bool {
    user.can(Ability::AttendanceManageAll) || user.solo
}

fn assert_models(user: &Actor) -> Result<&str> {
    let org_id = org_of(user)?;
    if !user.can(Ability::SettingsManage) || user.solo {
        return Err(Error::forbidden(Text::new(
            "Arbeitszeitmodelle gibt es nur in Team-Organisationen.",
            "Only team organisations have work-time models.",
        )));
    }
    Ok(org_id)
}

/// Whose recording is read: the caller, or for who reads all attendance
/// another member.
async fn person_of<'a>(
    app: &App,
    user: &'a Actor,
    org_id: &str,
    user_id: Option<&'a str>,
) -> Result<&'a str> {
    let user_id = user_id.unwrap_or(&user.id);
    if user_id != user.id
        && (!user.can(Ability::AttendanceReadAll) || get_membership(app, user_id, org_id).await?.is_none())
    {
        return Err(Error::forbidden(Text::NONE));
    }
    Ok(user_id)
}

/// The members' clocks may change: the layout of each reloads on `attendance`.
async fn notify_members(app: &App, org_id: &str) -> Result<()> {
    let ids: Vec<String> =
        db::query_scalar("select user_id from memberships where org_id = $1 order by user_id")
            .bind(org_id)
            .fetch_all(&app.db)
            .await?;
    app.events.publish_all(&ids, UserEvent::Attendance).await;
    Ok(())
}

async fn assert_model_of(app: &App, org_id: &str, id: &str) -> Result<()> {
    let found: bool =
        db::query_scalar("select exists(select 1 from work_models where id = $1 and org_id = $2)")
            .bind(id)
            .bind(org_id)
            .fetch_one(&app.db)
            .await?;
    if found { Ok(()) } else { Err(Error::not_found(Text::new("Modell nicht gefunden", "Model not found"))) }
}

/// People assigned to the model on any day.
async fn people_of_model(app: &App, org_id: &str, model_id: &str) -> Result<Vec<String>> {
    Ok(db::query_scalar(
        "select distinct user_id from work_assignments where org_id = $1 and model_id = $2 order by user_id",
    )
    .bind(org_id)
    .bind(model_id)
    .fetch_all(&app.db)
    .await?)
}

/// Inserts or replaces the mode row of a timeline for one day.
async fn upsert_mode_row(
    app: &App,
    org_id: &str,
    model_id: Option<&str>,
    valid_from: Date,
    mode: RecordingMode,
    user_id: &str,
) -> Result<String> {
    // Compared by day: the rollout row holds an instant, not a midnight (R5).
    let mut tx = app.db.begin().await?;
    let same: Option<String> = db::query_scalar(
        "update recording_modes set mode = $5 where id = (
           select id from recording_modes
           where org_id = $1 and model_id is not distinct from $2 and valid_from >= $3 and valid_from < $4
           order by valid_from limit 1)
         returning id",
    )
    .bind(org_id)
    .bind(model_id)
    .bind(app.zone.midnight_of(valid_from))
    .bind(app.zone.midnight_of(Zone::next(valid_from)))
    .bind(mode.as_str())
    .fetch_optional(&mut *tx)
    .await?;
    let id = match same {
        Some(id) => id,
        None => {
            let id = new_id("rm");
            db::query(
                "insert into recording_modes (id, org_id, model_id, valid_from, mode, created_by, created_at)
                 values ($1, $2, $3, $4, $5, $6, $7)",
            )
            .bind(&id)
            .bind(org_id)
            .bind(model_id)
            .bind(app.zone.midnight_of(valid_from))
            .bind(mode.as_str())
            .bind(user_id)
            .bind(now_ms())
            .execute(&mut *tx)
            .await?;
            id
        }
    };
    tx.commit().await?;
    Ok(id)
}

// ── Modes ────────────────────────────────────────────────────────────────────

/// The recording settings of a person with those of the organisation.
#[derive(Clone, Debug)]
pub struct PersonRecording {
    pub today: DayMode,
    /// The organisation's rows, its models and the person's assignments.
    pub recording: Recording,
    pub editable: bool,
    pub default_editable: bool,
}

pub async fn get(app: &App, user: &Actor, user_id: Option<&str>) -> Result<PersonRecording> {
    let org_id = org_of(user)?;
    let user_id = person_of(app, user, org_id, user_id).await?;
    let recording = load_recording(app, org_id, Some(&[user_id.to_owned()])).await?;
    Ok(PersonRecording {
        today: mode_on(&recording, user_id, app.zone.today()),
        recording,
        editable: may_manage_contract(user, user_id),
        default_editable: may_manage_default(user),
    })
}

pub async fn set_default(app: &App, user: &Actor, valid_from: Date, mode: RecordingMode) -> Result<String> {
    let org_id = org_of(user)?;
    if !may_manage_default(user) {
        return Err(Error::forbidden(Text::NONE));
    }
    let id = upsert_mode_row(app, org_id, None, valid_from, mode, &user.id).await?;
    notify_members(app, org_id).await?;
    Ok(id)
}

pub async fn delete_default(app: &App, user: &Actor, id: &str) -> Result<()> {
    let org_id = org_of(user)?;
    if !may_manage_default(user) {
        return Err(Error::forbidden(Text::NONE));
    }
    db::query("delete from recording_modes where id = $1 and org_id = $2 and model_id is null")
        .bind(id)
        .bind(org_id)
        .execute(&app.db)
        .await?;
    notify_members(app, org_id).await
}

#[derive(Clone, Copy, Debug)]
pub struct PersonSetting<'a> {
    pub user_id: &'a str,
    pub valid_from: Date,
    pub model_id: Option<&'a str>,
    /// `None` = follow the model / the default.
    pub mode: Option<RecordingMode>,
    /// Also a contract row from that day with the model's defaults (R12).
    pub create_contract: bool,
}

pub async fn set_person(app: &App, user: &Actor, s: PersonSetting<'_>) -> Result<String> {
    let org_id = org_of(user)?;
    if !may_manage_contract(user, s.user_id) {
        return Err(Error::forbidden(Text::new(
            "Die Erfassung pflegt die Verwaltung der Organisation.",
            "Recording is managed by the admins of the organisation.",
        )));
    }
    if s.user_id != user.id && get_membership(app, s.user_id, org_id).await?.is_none() {
        return Err(Error::forbidden(Text::NONE));
    }
    if let Some(model) = s.model_id {
        assert_model_of(app, org_id, model).await?;
    }

    let day = app.zone.midnight_of(s.valid_from);
    let write = async {
        let mut tx = app.db.begin().await?;
        let same: Option<String> = db::query_scalar(
            "update work_assignments set model_id = $5, mode = $6 where id = (
               select id from work_assignments
               where org_id = $1 and user_id = $2 and valid_from >= $3 and valid_from < $4
               order by valid_from limit 1)
             returning id",
        )
        .bind(org_id)
        .bind(s.user_id)
        .bind(day)
        .bind(app.zone.midnight_of(Zone::next(s.valid_from)))
        .bind(s.model_id)
        .bind(s.mode.map(RecordingMode::as_str))
        .fetch_optional(&mut *tx)
        .await?;
        let id = match same {
            Some(id) => id,
            None => {
                let id = new_id("wa");
                db::query(
                    "insert into work_assignments
                       (id, org_id, user_id, valid_from, model_id, mode, created_by, created_at)
                     values ($1, $2, $3, $4, $5, $6, $7, $8)",
                )
                .bind(&id)
                .bind(org_id)
                .bind(s.user_id)
                .bind(day)
                .bind(s.model_id)
                .bind(s.mode.map(RecordingMode::as_str))
                .bind(&user.id)
                .bind(now_ms())
                .execute(&mut *tx)
                .await?;
                id
            }
        };
        tx.commit().await?;
        Ok::<_, DbError>(id)
    };
    let done = write.await;
    let id = done.map_err(Error::from).map_err(|e| {
        if e.is_unique_violation() {
            return Error::conflict(Text::new(
                "Für diesen Tag gibt es schon eine Zeile.",
                "There is a row for this day already.",
            ));
        }
        e
    })?;

    if s.create_contract {
        let defaults = defaults_for(app, org_id, s.user_id, s.valid_from).await?;
        let row = ContractRow {
            user_id: s.user_id,
            org_id,
            valid_from: day.0,
            weekly_hours_target: defaults.weekly_hours,
            leave_days_per_year: defaults.leave_days,
            work_days: defaults.work_days.as_deref().and_then(work_days_json),
        };
        upsert_row(app, &row, None).await?;
    }
    app.events.publish(s.user_id, UserEvent::Attendance).await;
    Ok(id)
}

pub async fn delete_person(app: &App, user: &Actor, id: &str) -> Result<()> {
    let org_id = org_of(user)?;
    let person: Option<String> =
        db::query_scalar("select user_id from work_assignments where id = $1 and org_id = $2")
            .bind(id)
            .bind(org_id)
            .fetch_optional(&app.db)
            .await?;
    let person = person.ok_or_else(|| Error::not_found(Text::NONE))?;
    if !may_manage_contract(user, &person) {
        return Err(Error::forbidden(Text::NONE));
    }
    db::query("delete from work_assignments where id = $1").bind(id).execute(&app.db).await?;
    app.events.publish(&person, UserEvent::Attendance).await;
    Ok(())
}

// ── Models ───────────────────────────────────────────────────────────────────

/// A work-time model of a team organisation (specs/012 Q1).
#[derive(Clone, Debug, PartialEq)]
pub struct WorkModel {
    pub name: String,
    /// Its id and what a new contract starts with.
    pub defaults: ModelDefaultsLike,
    /// Mode valid today.
    pub mode: RecordingMode,
    pub modes: Vec<RecordingModeRow>,
    /// People assigned to it today.
    pub people: i32,
}

pub async fn list_models(app: &App, user: &Actor) -> Result<Vec<WorkModel>> {
    let org_id = org_of(user)?;
    if !user.can(Ability::SettingsRead) || user.solo {
        return Ok(vec![]);
    }
    let rec = load_recording(app, org_id, None).await?;
    let today = app.zone.today();
    let mut people: HashMap<String, i32> = HashMap::new();
    for user_id in rec.assignments.iter().map(|a| &a.user_id).collect::<HashSet<_>>() {
        let assignments = timelines_for(&rec, user_id).assignments;
        if let Some(model) = latest_on(&assignments, today).and_then(|a| a.model_id.clone()) {
            *people.entry(model).or_default() += 1;
        }
    }
    let of_model = |id: &str| -> Vec<RecordingModeRow> {
        rec.modes.iter().filter(|r| r.model_id.as_deref() == Some(id)).cloned().collect()
    };
    Ok(rec
        .models
        .iter()
        .map(|(name, defaults)| {
            let modes = of_model(&defaults.id);
            WorkModel {
                name: name.clone(),
                mode: latest_on(&modes, today).map_or(RecordingMode::Entries, |r| r.mode),
                modes,
                people: people.get(&defaults.id).copied().unwrap_or(0),
                defaults: defaults.clone(),
            }
        })
        .collect())
}

/// A field of a model: left as it is, cleared (as the organisation has it) or set.
pub type Change<T> = Option<Option<T>>;

/// What a new contract of the model starts with.
#[derive(Clone, Debug, Default)]
pub struct ModelFields {
    pub weekly_hours: Change<f64>,
    /// ISO weekdays.
    pub work_days: Change<Vec<i32>>,
    pub leave_days: Change<f64>,
}

impl ModelFields {
    fn check(&self) -> Result<()> {
        check(self.weekly_hours.flatten().is_none_or(|h| HOURS.contains(&h)), INVALID)?;
        check(self.leave_days.flatten().is_none_or(|d| LEAVE_DAYS.contains(&d)), INVALID)?;
        self.work_days.iter().flatten().try_for_each(|days| check_work_days(days))
    }

    fn work_days_json(&self) -> Option<String> {
        self.work_days.as_ref()?.as_deref().and_then(work_days_json)
    }
}

/// 1 to 80 characters after trimming.
fn model_name(name: &str) -> Result<&str> {
    let name = name.trim();
    check(!name.is_empty() && name.encode_utf16().count() <= 80, INVALID)?;
    Ok(name)
}

fn duplicate(e: Error) -> Error {
    if e.is_unique_violation() {
        Error::conflict(Text::new(
            "Ein Modell mit diesem Namen gibt es schon.",
            "There is a model with this name already.",
        ))
    } else {
        e
    }
}

pub async fn create_model(
    app: &App,
    user: &Actor,
    name: &str,
    mode: RecordingMode,
    fields: &ModelFields,
) -> Result<String> {
    let name = model_name(name)?;
    fields.check()?;
    let org_id = assert_models(user)?;
    let id = new_id("wm");
    // A new model has one mode for all days.
    let write = async {
        let mut tx = app.db.begin().await?;
        db::query(
            "insert into work_models
               (id, org_id, name, weekly_hours, work_days, leave_days, created_by, created_at, updated_at)
             values ($1, $2, $3, $4, $5, $6, $7, $8, $8)",
        )
        .bind(&id)
        .bind(org_id)
        .bind(name)
        .bind(fields.weekly_hours.flatten())
        .bind(fields.work_days_json())
        .bind(fields.leave_days.flatten())
        .bind(&user.id)
        .bind(now_ms())
        .execute(&mut *tx)
        .await?;
        db::query(
            "insert into recording_modes (id, org_id, model_id, valid_from, mode, created_by, created_at)
             values ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(new_id("rm"))
        .bind(org_id)
        .bind(&id)
        .bind(Midnight(0))
        .bind(mode.as_str())
        .bind(&user.id)
        .bind(now_ms())
        .execute(&mut *tx)
        .await?;
        tx.commit().await
    };
    let done: Result<(), DbError> = write.await;
    done.map_err(|e| duplicate(e.into()))?;
    Ok(id)
}

/// Contract defaults only prefill new rows; existing contracts stay (FR-018).
pub async fn update_model(
    app: &App,
    user: &Actor,
    id: &str,
    name: Option<&str>,
    fields: &ModelFields,
) -> Result<()> {
    let name = name.map(model_name).transpose()?;
    fields.check()?;
    let org_id = assert_models(user)?;
    let done = db::query(
        "update work_models set name = coalesce($3, name),
           weekly_hours = case when $4 then $5 else weekly_hours end,
           work_days = case when $6 then $7 else work_days end,
           leave_days = case when $8 then $9 else leave_days end,
           updated_at = $10
         where id = $1 and org_id = $2",
    )
    .bind(id)
    .bind(org_id)
    .bind(name)
    .bind(fields.weekly_hours.is_some())
    .bind(fields.weekly_hours.flatten())
    .bind(fields.work_days.is_some())
    .bind(fields.work_days_json())
    .bind(fields.leave_days.is_some())
    .bind(fields.leave_days.flatten())
    .bind(now_ms())
    .execute(&app.db)
    .await
    .map_err(|e| duplicate(e.into()))?;
    if done == 0 {
        return Err(Error::not_found(Text::new("Modell nicht gefunden", "Model not found")));
    }
    Ok(())
}

pub async fn set_model_mode(
    app: &App,
    user: &Actor,
    model_id: &str,
    valid_from: Date,
    mode: RecordingMode,
) -> Result<String> {
    let org_id = assert_models(user)?;
    assert_model_of(app, org_id, model_id).await?;
    let id = upsert_mode_row(app, org_id, Some(model_id), valid_from, mode, &user.id).await?;
    let people = people_of_model(app, org_id, model_id).await?;
    app.events.publish_all(&people, UserEvent::Attendance).await;
    Ok(id)
}

pub async fn delete_model_mode(app: &App, user: &Actor, id: &str) -> Result<()> {
    let org_id = assert_models(user)?;
    let found: Option<(String, i64)> = db::query_as(
        "select r.model_id, (select count(*) from recording_modes o where o.model_id = r.model_id)
         from recording_modes r where r.id = $1 and r.org_id = $2 and r.model_id is not null",
    )
    .bind(id)
    .bind(org_id)
    .fetch_optional(&app.db)
    .await?;
    let (model_id, rows) = found.ok_or_else(|| Error::not_found(Text::NONE))?;
    if rows <= 1 {
        return Err(Error::conflict(Text::new(
            "Ein Modell braucht mindestens eine Zeile.",
            "A model needs at least one row.",
        )));
    }
    db::query("delete from recording_modes where id = $1").bind(id).execute(&app.db).await?;
    let people = people_of_model(app, org_id, &model_id).await?;
    app.events.publish_all(&people, UserEvent::Attendance).await;
    Ok(())
}

pub async fn delete_model(app: &App, user: &Actor, id: &str) -> Result<()> {
    let org_id = assert_models(user)?;
    assert_model_of(app, org_id, id).await?;
    let people = people_of_model(app, org_id, id).await?.len();
    if people > 0 {
        return Err(Error::conflict(text!(
            "Noch {people} Personen sind diesem Modell zugeordnet.",
            "{people} people are still assigned to this model."
        )));
    }
    db::query("delete from work_models where id = $1").bind(id).execute(&app.db).await?;
    Ok(())
}

// ── Contract defaults ────────────────────────────────────────────────────────

async fn defaults_for(app: &App, org_id: &str, user_id: &str, valid_from: Date) -> Result<ContractDefaults> {
    let org = async {
        let org: Option<(f64, Option<f64>)> =
            db::query_as("select weekly_hours_target, default_leave_days from organizations where id = $1")
                .bind(org_id)
                .fetch_optional(&app.db)
                .await?;
        org.ok_or_else(|| Error::not_found(Text::NONE))
    };
    let person = [user_id.to_owned()];
    let (org, rec, contracts) = tokio::try_join!(
        org,
        load_recording(app, org_id, Some(&person)),
        load_contracts(app, org_id, Some(user_id)),
    )?;
    let models: Vec<ModelDefaultsLike> = rec.models.iter().map(|(_, m)| m.clone()).collect();
    let contracts: Vec<_> = contracts.iter().map(|c| contract_period(&app.zone, c)).collect();
    Ok(compute_defaults(
        valid_from,
        &timelines_for(&rec, user_id).assignments,
        &models,
        &contracts,
        OrgDefaults { weekly_hours: org.0, leave_days: org.1 },
    ))
}

/// What a new contract row from `valid_from` is prefilled with (R12, FR-018).
pub async fn contract_defaults(
    app: &App,
    user: &Actor,
    user_id: Option<&str>,
    valid_from: Date,
) -> Result<ContractDefaults> {
    let org_id = org_of(user)?;
    let user_id = person_of(app, user, org_id, user_id).await?;
    defaults_for(app, org_id, user_id, valid_from).await
}
