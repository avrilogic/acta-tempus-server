//! With PostgreSQL: what depends on the clock, on two calls at once or on who asks.

use acta_leave::leave_requests::update_leave;
use acta_platform::db;
use acta_platform::testdb::{People, seed_people, with};
use acta_platform::zone::Midnight;
use acta_platform::{App, Error, Kind, Result, now_ms};
use acta_rules::leave::days::{AbsenceType, SpecialDayKind};
use acta_rules::leave::requests::LeaveRange;
use acta_rules::org::Ids;
use acta_rules::worktime::contract_defaults::DefaultsSource;
use acta_rules::worktime::mode::{ModeSource, RecordingMode};
use jiff::civil::{Date, Weekday, date};

use crate::attendance::*;
use crate::recording::*;
use crate::reminders::{Sent, previous_workday, run_reminders, scheduled};
use crate::settings::{
    LeaveSettingsPatch, get_settings, list_member_worktimes, update_leave_settings, update_work_settings,
};
use crate::special_days::{NewSpecialDay, add_special_day, delete_special_day, list_special_days};
use crate::work_contracts::{NewContract, delete_contract, get_own_contracts, upsert_contract};
use crate::worktime::*;

const HOUR: i64 = 3_600_000;

async fn run(app: &App, sql: impl Into<String>) {
    app.db.script(&sql.into()).await.unwrap();
}

async fn count(app: &App, sql: &'static str) -> i64 {
    db::query_scalar(sql).fetch_one(&app.db).await.unwrap()
}

/// The instant of a local time.
fn at(app: &App, day: Date, hour: i8, minute: i8) -> i64 {
    app.zone.ms_of(day.at(hour, minute, 0, 0))
}

fn kind<T: std::fmt::Debug>(result: Result<T>) -> Kind {
    match result.unwrap_err() {
        Error::Refusal { kind, .. } => kind,
        Error::Fault(e) => panic!("{e}"),
    }
}

async fn record(app: &App, id: &str, user_id: &str, day: Date, from: i64, to: Option<i64>) {
    db::query(
        "insert into attendance_records (id, user_id, org_id, date, clocked_in, clocked_out, created_at, updated_at)
         values ($1, $2, 'org-one', $3, $4, $5, $4, $4)",
    )
    .bind(id)
    .bind(user_id)
    .bind(app.zone.midnight_of(day))
    .bind(from)
    .bind(to)
    .execute(&app.db)
    .await
    .unwrap();
}

async fn entry(app: &App, id: &str, user_id: &str, from: i64, hours: i64) {
    db::query(
        "insert into time_entries (id, user_id, project_id, description, date, started_at, duration_sec)
         values ($1, $2, 'p-one', '', $3, $4, $5)",
    )
    .bind(id)
    .bind(user_id)
    .bind(Midnight(from))
    .bind(from)
    .bind(i32::try_from(hours * 3600).unwrap())
    .execute(&app.db)
    .await
    .unwrap();
}

async fn record_with_the_clock(app: &App, people: &People) {
    set_default(app, &people.admin, date(2020, 1, 1), RecordingMode::Clock).await.unwrap();
}

#[tokio::test]
async fn two_clock_ins_at_once_make_one_record() {
    with(async |app: App| {
        let people = seed_people(&app).await;
        let me = &people.member;
        // Recorded from entries: there is no clock to press.
        assert_eq!(kind(clock_in(&app, me, RecordType::Work, "").await), Kind::Conflict);

        record_with_the_clock(&app, &people).await;
        let (a, b) =
            tokio::join!(clock_in(&app, me, RecordType::Work, ""), clock_in(&app, me, RecordType::Work, ""));
        let (done, refused) = if a.is_ok() { (a, b) } else { (b, a) };
        assert_eq!(kind(refused), Kind::Conflict);
        assert_eq!(count(&app, "select count(*) from attendance_records").await, 1);

        let (id, clocked_in) = done.unwrap();
        let ids = Ids { org_id: &people.org_id, user_id: &me.id };
        let today = attendance_today(&app, ids, clocked_in + 60_000).await.unwrap();
        assert_eq!(today.day.day.presence_sec, 60);
        assert_eq!(today.day.records[0].id, id);
    })
    .await;
}

#[tokio::test]
async fn clocking_out_books_the_timer_once() {
    with(async |app: App| {
        let people = seed_people(&app).await;
        let me = &people.member;
        let now = now_ms();
        record(&app, "att", &me.id, app.zone.today(), now - 4 * HOUR, None).await;
        // An hour, a pause of an hour, and running again for an hour.
        run(
            &app,
            format!(
                "insert into active_timers (user_id, org_id, project_id, state, started_at, segment_started_at,
                                            accumulated_ms, segments, updated_at)
                 values ('u-member', 'org-one', 'p-one', 'running', {0}, {2}, {HOUR}, '[[{0}, {1}]]', {2})",
                now - 3 * HOUR,
                now - 2 * HOUR,
                now - HOUR,
            ),
        )
        .await;

        assert_eq!(kind(clock_out(&app, &people.admin, "att", None).await), Kind::Forbidden);
        let (a, b) =
            tokio::join!(clock_out(&app, me, "att", Some("fertig")), clock_out(&app, me, "att", None));
        let (done, refused) = if a.is_ok() { (a, b) } else { (b, a) };
        assert_eq!(kind(refused), Kind::Conflict);
        let (clocked_out, entries) = done.unwrap();
        assert_eq!(entries.len(), 2);
        let last = entries.iter().max_by_key(|e| e.started_at).unwrap();
        assert!((last.started_at + i64::from(last.duration_sec) * 1000 - clocked_out).abs() <= 1000);
        assert_eq!(count(&app, "select count(*) from time_entries").await, 2);
        assert_eq!(count(&app, "select count(*) from active_timers").await, 0);
    })
    .await;
}

#[tokio::test]
async fn a_clock_out_forgotten_yesterday() {
    with(async |app: App| {
        let people = seed_people(&app).await;
        let me = &people.member;
        let ids = Ids { org_id: &people.org_id, user_id: &me.id };
        // An ordinary day, and the days after the clock went back and forward.
        for today in [date(2026, 7, 15), date(2026, 10, 26), date(2026, 3, 30)] {
            let yesterday = today.yesterday().unwrap();
            let id = format!("att-{yesterday}");
            record(&app, &id, &me.id, yesterday, at(&app, yesterday, 9, 0), None).await;
            let now = at(&app, today, 8, 0);
            let open = async || attendance_today(&app, ids, now).await.unwrap().unresolved_prev.map(|r| r.id);
            assert_eq!(open().await.as_ref(), Some(&id), "{today}");

            assert_eq!(
                kind(resolve_unresolved(&app, &people.admin, &id, Resolution::Ignore).await),
                Kind::Forbidden
            );
            let end = Resolution::Correct(at(&app, yesterday, 17, 0));
            let how = if today.month() == 7 { Resolution::Ignore } else { end };
            resolve_unresolved(&app, me, &id, how).await.unwrap();
            assert_eq!(open().await, None, "{today}");
        }
        assert_eq!(count(&app, "select count(*) from attendance_records where unresolved").await, 1);
    })
    .await;
}

#[tokio::test]
async fn over_midnight_while_the_clock_changes() {
    with(async |app: App| {
        let people = seed_people(&app).await;
        // Both record the same nights, one with the clock, one from entries.
        for (n, first, hours) in [(1, date(2026, 10, 24), 9), (2, date(2026, 3, 28), 7)] {
            let (from, to) = (at(&app, first, 22, 0), at(&app, first.tomorrow().unwrap(), 6, 0));
            assert_eq!(to - from, hours * HOUR);
            record(&app, &format!("att-{n}"), &people.member.id, first, from, Some(to)).await;
            entry(&app, &format!("e-{n}"), &people.admin.id, from, hours).await;
        }
        let setting = PersonSetting {
            user_id: &people.member.id,
            valid_from: date(2020, 1, 1),
            model_id: None,
            mode: Some(RecordingMode::Clock),
            create_contract: false,
        };
        set_person(&app, &people.admin, setting).await.unwrap();

        let ids = [people.member.id.clone(), people.admin.id.clone()];
        for (first, next_day) in [(date(2026, 10, 24), 7), (date(2026, 3, 28), 5)] {
            let to = first.tomorrow().unwrap();
            let now = at(&app, date(2026, 12, 1), 12, 0);
            let people = attendance_days_of(&app, &ids, &people.org_id, first, to, now).await.unwrap();
            let sec =
                |person: usize| -> Vec<i32> { people[person].iter().map(|d| d.day.actual_sec).collect() };
            // A session counts on the day it began, an entry on each day it touches.
            assert_eq!(sec(0), [(2 + next_day) * 3600, 0], "{first}");
            assert_eq!(sec(1), [2 * 3600, next_day * 3600], "{first}");
        }
        let october = calendar_month(&app, &people.admin, 2026, 10, Some(&people.member.id)).await.unwrap();
        assert_eq!((october.len(), october[30].day.date), (31, date(2026, 10, 31)));
    })
    .await;
}

#[tokio::test]
async fn an_admin_changes_a_member_and_a_member_nobody_else() {
    with(async |app: App| {
        let people = seed_people(&app).await;
        let (admin, member, other) = (&people.admin, &people.member, &people.other_admin);
        let day = date(2026, 7, 15);
        for (id, user) in [("of-member", member), ("of-admin", admin)] {
            record(&app, id, &user.id, day, at(&app, day, 9, 0), Some(at(&app, day, 17, 0))).await;
        }
        let patch = RecordPatch { clocked_out: Some(at(&app, day, 18, 0)), ..RecordPatch::default() };
        correct_record(&app, admin, "of-member", &patch).await.unwrap();
        correct_record(&app, member, "of-member", &patch).await.unwrap();
        assert_eq!(kind(correct_record(&app, member, "of-admin", &patch).await), Kind::Forbidden);
        assert_eq!(kind(correct_record(&app, other, "of-member", &patch).await), Kind::Forbidden);
        assert_eq!(kind(delete_record(&app, member, "of-member").await), Kind::Forbidden);
        delete_record(&app, other, "of-member").await.unwrap();
        assert_eq!(count(&app, "select count(*) from attendance_records").await, 2);

        let (from, to) = (at(&app, day, 0, 0), at(&app, day, 23, 0));
        let read = async |user, whose: &str| history(&app, user, from, to, Some(whose)).await;
        assert_eq!(read(admin, &member.id).await.unwrap()[0].records[0].clocked_out, patch.clocked_out);
        assert_eq!(kind(read(member, &admin.id).await), Kind::Forbidden);
        assert_eq!(kind(read(other, &member.id).await), Kind::Forbidden);

        // Contracts: the admin's, and one row per day.
        let contract = NewContract {
            user_id: Some(&member.id),
            valid_from: date(2026, 1, 1),
            weekly_hours_target: 40.0,
            note: "",
            leave_days_per_year: Some(30.0),
            work_days: &[5, 1, 1],
            employer: "nur privat",
        };
        assert_eq!(kind(upsert_contract(&app, member, contract).await), Kind::Forbidden);
        assert_eq!(kind(upsert_contract(&app, other, contract).await), Kind::Forbidden);
        let id = upsert_contract(&app, admin, contract).await.unwrap();
        let half = NewContract { weekly_hours_target: 20.0, ..contract };
        assert_eq!(upsert_contract(&app, admin, half).await.unwrap(), id);
        let own = get_own_contracts(&app, member).await.unwrap();
        assert_eq!((own.contracts.len(), own.editable, own.active_weekly_hours), (1, false, Some(20.0)));
        assert_eq!(
            (&own.contracts[0].work_days, own.contracts[0].employer.as_str()),
            (&Some(vec![1, 5]), "")
        );
        let members = list_member_worktimes(&app, admin).await.unwrap();
        let active = |id: &str| members.iter().find(|m| m.user_id == id).unwrap().active_contract.clone();
        assert_eq!((active(&member.id), active(&admin.id)), (Some((20.0, id.clone())), None));

        // Special days: the admin's, seen in the settings.
        let closure = NewSpecialDay {
            kind: SpecialDayKind::Closure,
            half_day: false,
            date_from: day,
            date_to: None,
            yearly: true,
            note: " Betriebsferien ",
            user_id: None,
        };
        assert_eq!(kind(add_special_day(&app, member, closure).await), Kind::Forbidden);
        assert_eq!(
            kind(add_special_day(&app, admin, NewSpecialDay { user_id: Some("u-other"), ..closure }).await),
            Kind::Forbidden
        );
        let closure = add_special_day(&app, admin, closure).await.unwrap();
        let kept = get_settings(&app, admin).await.unwrap().1.unwrap();
        assert_eq!((kept.special_days[0].note.as_str(), kept.members.len()), ("Betriebsferien", 2));
        assert!(get_settings(&app, member).await.unwrap().1.is_none());
        update_work_settings(&app, admin, 38.5, &[1, 2, 3, 4]).await.unwrap();
        let until = |text: &str| LeaveSettingsPatch {
            leave_carryover_until: Some(text.into()),
            ..LeaveSettingsPatch::default()
        };
        update_leave_settings(&app, admin, &until("03-31")).await.unwrap();
        assert_eq!(kind(update_leave_settings(&app, admin, &until("3-31")).await), Kind::Invalid);
        assert_eq!(kind(update_leave_settings(&app, member, &until("")).await), Kind::Forbidden);
        let org = get_settings(&app, member).await.unwrap().0;
        assert_eq!((org.weekly_hours_target, org.work_days()), (38.5, vec![1, 2, 3, 4]));
        assert_eq!((org.leave_carryover_until.as_str(), org.default_leave_days), ("03-31", None));
        delete_special_day(&app, admin, &closure).await.unwrap();
        assert!(list_special_days(&app, admin).await.unwrap().is_empty());

        // Single days of absence: sickness is a row, vacation a leave that is withdrawn.
        let monday = app.zone.today().nth_weekday(1, Weekday::Monday).unwrap();
        let sick = add_absence(&app, member, monday, AbsenceType::Sick, false, "").await.unwrap();
        assert_eq!(kind(delete_absence(&app, other, &sick).await), Kind::Forbidden);
        delete_absence(&app, admin, &sick).await.unwrap();
        let leave = add_absence(&app, member, monday, AbsenceType::Vacation, true, "").await.unwrap();
        delete_absence(&app, member, &leave).await.unwrap();
        assert_eq!(count(&app, "select count(*) from work_absences").await, 0);
        assert_eq!(count(&app, "select count(*) from leaves where status = 'withdrawn'").await, 1);
        let range = LeaveRange { from: monday, to: monday, half_start: false, half_end: false };
        assert!(update_leave(&app, member, &leave, 1, range, None).await.is_err());

        assert_eq!(kind(delete_contract(&app, other, &id).await), Kind::Forbidden);
        delete_contract(&app, admin, &id).await.unwrap();
    })
    .await;
}

#[tokio::test]
async fn the_mode_of_a_day_from_person_model_and_organisation() {
    with(async |app: App| {
        let people = seed_people(&app).await;
        let (admin, me) = (&people.admin, &people.member);
        let today = app.zone.today();
        let mode = async || {
            let m = mode_today(&app, &me.id, &people.org_id).await.unwrap();
            (m.mode, m.source)
        };
        assert_eq!(mode().await, (RecordingMode::Entries, ModeSource::Default));

        // The same day twice is one row; tomorrow's does not count yet.
        let row = set_default(&app, admin, today, RecordingMode::Entries).await.unwrap();
        assert_eq!(set_default(&app, admin, today, RecordingMode::Clock).await.unwrap(), row);
        set_default(&app, admin, today.tomorrow().unwrap(), RecordingMode::Entries).await.unwrap();
        assert_eq!(mode().await, (RecordingMode::Clock, ModeSource::Organisation));
        assert_eq!(kind(set_default(&app, me, today, RecordingMode::Clock).await), Kind::Forbidden);

        let fields = ModelFields { weekly_hours: Some(Some(30.0)), ..ModelFields::default() };
        let model = create_model(&app, admin, " Büro ", RecordingMode::Entries, &fields).await.unwrap();
        assert_eq!(
            kind(create_model(&app, admin, "Büro", RecordingMode::Clock, &fields).await),
            Kind::Conflict
        );
        let setting = PersonSetting {
            user_id: &me.id,
            valid_from: today,
            model_id: Some(&model),
            mode: None,
            create_contract: true,
        };
        assert_eq!(kind(set_person(&app, me, setting).await), Kind::Forbidden);
        let assignment = set_person(&app, admin, setting).await.unwrap();
        assert_eq!(mode().await, (RecordingMode::Entries, ModeSource::Model));
        assert_eq!(get_own_contracts(&app, me).await.unwrap().active_weekly_hours, Some(30.0));
        // The next row follows the contract, no longer the model.
        let defaults = contract_defaults(&app, admin, Some(&me.id), today).await.unwrap();
        assert_eq!((defaults.weekly_hours, defaults.source), (30.0, DefaultsSource::Contract));

        let own = PersonSetting { mode: Some(RecordingMode::Clock), create_contract: false, ..setting };
        assert_eq!(set_person(&app, admin, own).await.unwrap(), assignment);
        assert_eq!(mode().await, (RecordingMode::Clock, ModeSource::Person));

        // A model with people or with its last row stays.
        assert_eq!(kind(delete_model(&app, admin, &model).await), Kind::Conflict);
        let listed = list_models(&app, admin).await.unwrap();
        assert_eq!((listed[0].name.as_str(), listed[0].people), ("Büro", 1));
        assert_eq!(kind(delete_model_mode(&app, admin, &listed[0].modes[0].id).await), Kind::Conflict);
        let clear = ModelFields { weekly_hours: Some(None), ..ModelFields::default() };
        update_model(&app, admin, &model, None, &clear).await.unwrap();
        let added = set_model_mode(&app, admin, &model, today, RecordingMode::Clock).await.unwrap();
        let changed = list_models(&app, admin).await.unwrap().remove(0);
        assert_eq!((changed.mode, changed.modes.len()), (RecordingMode::Clock, 2));
        assert_eq!((changed.name.as_str(), changed.defaults.weekly_hours), ("Büro", None));
        delete_model_mode(&app, admin, &added).await.unwrap();

        delete_person(&app, admin, &assignment).await.unwrap();
        delete_model(&app, admin, &model).await.unwrap();
        delete_default(&app, admin, &row).await.unwrap();
        let left = get(&app, me, None).await.unwrap();
        assert_eq!((left.recording.modes.len(), left.recording.models.len()), (1, 0));
        assert_eq!((left.today.source, left.editable), (ModeSource::Default, false));
    })
    .await;
}

#[test]
fn the_workday_before() {
    let week = [1, 2, 3, 4, 5];
    assert_eq!(previous_workday(date(2026, 10, 26), &week), Some(date(2026, 10, 23)));
    assert_eq!(previous_workday(date(2026, 10, 27), &week), Some(date(2026, 10, 26)));
    assert_eq!(previous_workday(date(2026, 10, 27), &[2]), Some(date(2026, 10, 20)));
    assert_eq!(previous_workday(date(2026, 10, 27), &[]), None);
}

#[tokio::test]
async fn two_ticks_at_once_send_each_reminder_once() {
    with(async |app: App| {
        let people = seed_people(&app).await;
        // Wednesday morning, after the first reminder about last year's leave.
        let now = at(&app, date(2026, 1, 21), 10, 0);
        for user in [&people.member, &people.admin] {
            let contract = NewContract {
                user_id: Some(&user.id),
                valid_from: date(2025, 1, 1),
                weekly_hours_target: 40.0,
                note: "",
                leave_days_per_year: (user.id == people.member.id).then_some(30.0),
                work_days: &[],
                employer: "",
            };
            upsert_contract(&app, &people.admin, contract).await.unwrap();
            let recent = at(&app, date(2026, 1, 14), 9, 0);
            entry(&app, &format!("e-{}", user.id), &user.id, recent, 8).await;
        }
        run(&app, "update organizations set leave_carryover_until = '03-31'").await;
        // Neither booked anything on Tuesday, but the admin was ill.
        // A carry-over starts with the first year that has a leave.
        for (statement, day) in [
            (
                "insert into work_absences (id, org_id, user_id, date, type, created_at)
                 values ('abs', 'org-one', 'u-admin', $1, 'sick', $2)",
                date(2026, 1, 20),
            ),
            (
                "insert into leaves (id, org_id, user_id, date_from, date_to, status, created_by, created_at, updated_at)
                 values ('lv', 'org-one', 'u-member', $1, $1, 'approved', 'u-member', $2, $2)",
                date(2025, 7, 14),
            ),
        ] {
            db::query(statement).bind(app.zone.midnight_of(day)).bind(now).execute(&app.db).await.unwrap();
        }
        run(
            &app,
            format!(
                "insert into active_timers (user_id, org_id, project_id, state, started_at, segment_started_at, updated_at)
                 values ('u-member', 'org-one', 'p-one', 'running', {0}, {0}, {0});",
                now - 9 * HOUR,
            ),
        )
        .await;
        let monday = date(2026, 1, 19);
        record(&app, "att", &people.member.id, monday, at(&app, monday, 9, 0), None).await;

        let (a, b) = tokio::join!(scheduled(&app, now), scheduled(&app, now));
        let (a, b) = (a.unwrap(), b.unwrap());
        let sum = Sent {
            timers: a.timers + b.timers,
            attendance: a.attendance + b.attendance,
            missing: a.missing + b.missing,
            carryover: a.carryover + b.carryover,
            pruned: a.pruned + b.pruned,
        };
        assert_eq!(sum, Sent { timers: 1, attendance: 1, missing: 1, carryover: 1, pruned: 0 });
        assert_eq!(
            count(&app, "select count(*) from notifications where user_id = 'u-member'").await,
            4
        );
        assert_eq!(run_reminders(&app, now).await.unwrap(), Sent::default());
    })
    .await;
}
