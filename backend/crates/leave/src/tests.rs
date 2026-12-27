//! Leave against a database of its own.
#![allow(clippy::unwrap_used, reason = "test code: a panic is the failed test")]

use acta_platform::db;
use acta_platform::testdb::{People, seed_people, with};
use acta_platform::{App, Error, Kind};
use acta_rules::leave::balance::AdjustmentKind;
use acta_rules::leave::dates::{add_days, key_of, year_of};
use acta_rules::leave::days::LeaveStatus;
use acta_rules::leave::requests::LeaveRange;
use jiff::civil::Date;
use serde_json::Value;

use crate::leave_account::{self, NewAdjustment, YearChange};
use crate::leave_requests::{
    self, TeamDayKind, create_leave, decide_leave, get_leave, list_leaves, pending_requests, set_half_day,
    team_leave, update_leave, withdraw_leave,
};

fn days(from: Date, to: Date) -> LeaveRange {
    LeaveRange { from, to, half_start: false, half_end: false }
}

/// The Monday of the week `weeks` from now.
fn monday(app: &App, weeks: i32) -> Date {
    let today = app.zone.today();
    add_days(today, weeks * 7 - i32::from(today.weekday().to_monday_zero_offset()))
}

/// The people, each with 30 days of leave and Monday to Friday for years.
async fn people(app: &App) -> People {
    let people = seed_people(app).await;
    let start = key_of(year_of(app.zone.today()) - 3, 1, 1);
    db::query(
        "insert into work_time_contracts
           (id, user_id, org_id, valid_from, weekly_hours_target, leave_days_per_year, created_at)
         select 'wtc-' || user_id, user_id, org_id, $1, 40, 30, 0 from memberships",
    )
    .bind(app.zone.start_of(start))
    .execute(&app.db)
    .await
    .unwrap();
    people
}

async fn run(app: &App, sql: &str) {
    app.db.script(sql).await.unwrap();
}

/// Kind and text of a refusal.
fn refused<T: std::fmt::Debug>(result: Result<T, Error>) -> (Kind, String) {
    match result.unwrap_err() {
        Error::Refusal { kind, message } => (kind, message.de.into_owned()),
        fault => panic!("{fault}"),
    }
}

/// Type, data and whether it is read, by time.
async fn notices(app: &App, user_id: &str) -> Vec<(String, Value, bool)> {
    db::query_as(
        "select type, data, read_at is not null from notifications where user_id = $1 order by created_at, id",
    )
    .bind(user_id)
    .fetch_all(&app.db)
    .await
    .unwrap()
}

#[tokio::test]
async fn one_leave_per_day_also_for_two_requests_at_once() {
    with(async |app: App| {
        let p = people(&app).await;
        let week = monday(&app, 3);
        let friday = add_days(week, 4);
        let range = days(week, friday);
        let (a, b) = tokio::join!(
            create_leave(&app, &p.member, None, range, "a"),
            create_leave(&app, &p.member, None, range, "b"),
        );
        assert!(a.is_ok() != b.is_ok(), "{a:?} {b:?}");
        let (kind, text) = refused(a.and(b));
        assert_eq!(kind, Kind::Conflict);
        let day = |d: Date| format!("{:02}.{:02}.", d.day(), d.month());
        let expected =
            format!("Für diese Tage ist schon Urlaub eingetragen ({}–{}).", day(week), day(friday));
        assert_eq!(text, expected);

        // The last day alone overlaps too, a weekend costs nothing, a colleague is free.
        let later = days(friday, add_days(friday, 4));
        assert_eq!(refused(create_leave(&app, &p.member, None, later, "").await).0, Kind::Conflict);
        let weekend = days(add_days(week, 5), add_days(week, 6));
        let none = refused(create_leave(&app, &p.member, None, weekend, "").await);
        assert_eq!(none, (Kind::Invalid, "Im Zeitraum liegt kein Urlaubstag.".to_owned()));
        assert!(create_leave(&app, &p.admin, None, range, "").await.is_ok());

        // A change that touches the other leave is refused, one with an old version as well.
        let next = days(add_days(week, 7), add_days(week, 8));
        let second = create_leave(&app, &p.member, None, next, "").await.unwrap();
        let onto = update_leave(&app, &p.member, &second.id, 1, later, None).await;
        assert_eq!(refused(onto).0, Kind::Conflict);
        let moved = days(next.from, next.from);
        let moved_once = update_leave(&app, &p.member, &second.id, 1, moved, Some(" neu ")).await.unwrap();
        assert_eq!(moved_once.version, 2);
        let stale = refused(update_leave(&app, &p.member, &second.id, 1, next, None).await);
        assert_eq!(
            stale,
            (Kind::Conflict, "Der Urlaub wurde inzwischen geändert. Bitte neu laden.".to_owned())
        );
        let row = get_leave(&app, &p.member, &second.id).await.unwrap();
        assert_eq!((row.range, row.note.as_str()), (moved, "neu"));
    })
    .await;
}

#[tokio::test]
async fn a_member_changes_only_days_from_today_on() {
    with(async |app: App| {
        let p = people(&app).await;
        let member = Some("u-member");
        let today = app.zone.today();
        let begun = days(add_days(today, -7), add_days(today, 7));
        let past = "Urlaub in der Vergangenheit ändert die Verwaltung deiner Organisation.";
        let by_member = refused(create_leave(&app, &p.member, None, begun, "").await);
        assert_eq!(by_member, (Kind::Forbidden, past.to_owned()));

        let leave = create_leave(&app, &p.admin, member, begun, "").await.unwrap();
        assert_eq!(leave.status, Some(LeaveStatus::Approved), "an admin decides with recording");
        let shorter = days(begun.from, add_days(today, 3));
        let preview = leave_requests::preview_leave(&app, &p.member, None, shorter, Some(&leave.id));
        assert!(!preview.await.unwrap().past_locked);
        let v2 = update_leave(&app, &p.member, &leave.id, 1, shorter, None).await.unwrap();
        assert_eq!((v2.version, v2.status), (2, Some(LeaveStatus::Requested)));
        let other_past = days(add_days(begun.from, 1), shorter.to);
        let preview = leave_requests::preview_leave(&app, &p.member, None, other_past, Some(&leave.id));
        assert!(preview.await.unwrap().past_locked);
        let changed = update_leave(&app, &p.member, &leave.id, 2, other_past, None).await;
        assert_eq!(refused(changed), (Kind::Forbidden, past.to_owned()));
        let withdrawn = refused(withdraw_leave(&app, &p.member, &leave.id, Some(2)).await);
        assert_eq!(withdrawn.0, Kind::Forbidden);

        // Nobody else's leave, and none of another organisation.
        let next = days(monday(&app, 4), monday(&app, 4));
        let for_admin = create_leave(&app, &p.member, Some("u-admin"), next, "").await;
        assert_eq!(refused(for_admin).1, "Urlaub anderer trägt die Verwaltung ein.");
        let elsewhere = create_leave(&app, &p.other_admin, member, next, "").await;
        assert_eq!(refused(elsewhere).0, Kind::Forbidden);
        let unseen = refused(get_leave(&app, &p.other_admin, &leave.id).await);
        assert_eq!(unseen, (Kind::NotFound, "Den Urlaub gibt es nicht mehr.".to_owned()));

        withdraw_leave(&app, &p.admin, &leave.id, Some(2)).await.unwrap();
        assert!(list_leaves(&app, &p.member, None, begun.from, begun.to, true).await.unwrap().is_empty());
        let status = get_leave(&app, &p.member, &leave.id).await.unwrap().status;
        assert_eq!(status, LeaveStatus::Withdrawn, "never deleted");
    })
    .await;
}

#[tokio::test]
async fn half_days_and_a_split() {
    with(async |app: App| {
        let p = people(&app).await;
        let week = monday(&app, 3);
        let friday = add_days(week, 4);
        let id = create_leave(&app, &p.admin, None, days(week, friday), "Harz").await.unwrap().id;

        let first = set_half_day(&app, &p.admin, &id, 1, week, true).await.unwrap();
        assert_eq!((first.version, first.split_id), (2, None));
        let same = set_half_day(&app, &p.admin, &id, 2, add_days(week, 1), false).await.unwrap();
        assert_eq!((same.version, same.status), (2, None), "nothing to change");
        let outside = refused(set_half_day(&app, &p.admin, &id, 2, add_days(week, 5), true).await);
        assert_eq!(outside, (Kind::Invalid, "Der Tag liegt nicht im Urlaub.".to_owned()));

        let wednesday = add_days(week, 2);
        let split = set_half_day(&app, &p.admin, &id, 2, wednesday, true).await.unwrap();
        let rows = list_leaves(&app, &p.admin, None, week, friday, false).await.unwrap();
        let expected = [
            (id, LeaveRange { from: week, to: wednesday, half_start: true, half_end: true }),
            (split.split_id.unwrap(), days(add_days(week, 3), friday)),
        ];
        assert_eq!(rows.iter().map(|r| (r.id.clone(), r.range)).collect::<Vec<_>>(), expected);
        assert!(rows.iter().all(|r| r.note == "Harz"));

        let costs = leave_account::person_days(&app, &p.admin, None, week, friday).await.unwrap();
        assert_eq!(costs.iter().map(|d| d.cost.leave).collect::<Vec<_>>(), [0.5, 1.0, 0.5, 1.0, 1.0]);
    })
    .await;
}

#[tokio::test]
async fn a_request_is_approved_or_declined_by_another_admin() {
    with(async |app: App| {
        let p = people(&app).await;
        let week = monday(&app, 3);
        let range = days(week, add_days(week, 6));
        let ms = |day: Date| app.zone.start_of(day);
        let id = create_leave(&app, &p.member, None, range, "").await.unwrap().id;

        let data = serde_json::json!({ "name": "Mia Member", "from": ms(range.from), "to": ms(range.to), "days": 5.0 });
        assert_eq!(notices(&app, "u-admin").await, [("leave.requested".to_owned(), data, false)]);
        let pending = pending_requests(&app, &p.admin).await.unwrap();
        assert_eq!(pending.len(), 1);
        assert_eq!((pending[0].name.as_str(), pending[0].days), ("Mia Member", 5.0));
        assert!(pending_requests(&app, &p.member).await.unwrap().is_empty());
        assert!(pending_requests(&app, &p.other_admin).await.unwrap().is_empty());

        assert_eq!(refused(decide_leave(&app, &p.member, &id, 1, true, "").await).0, Kind::Forbidden);
        let elsewhere = refused(decide_leave(&app, &p.other_admin, &id, 1, true, "").await);
        assert_eq!(elsewhere, (Kind::NotFound, "Den Antrag gibt es nicht mehr.".to_owned()));
        let stale = refused(decide_leave(&app, &p.admin, &id, 7, true, "").await);
        assert_eq!(stale.1, "Der Antrag wurde inzwischen geändert. Bitte neu laden.");
        assert!(notices(&app, "u-member").await.is_empty());

        assert_eq!(decide_leave(&app, &p.admin, &id, 1, true, "").await.unwrap(), 2);
        assert_eq!(get_leave(&app, &p.member, &id).await.unwrap().status, LeaveStatus::Approved);
        let decided = notices(&app, "u-member").await;
        assert_eq!(decided[0].0, "leave.decided");
        assert_eq!((&decided[0].1["approved"], &decided[0].1["admin"]), (&1.into(), &"Ada Admin".into()));
        assert!(notices(&app, "u-admin").await[0].2, "nothing left to do");
        let again = refused(decide_leave(&app, &p.admin, &id, 2, false, "").await);
        assert_eq!(again, (Kind::Conflict, "Der Antrag ist schon entschieden oder zurückgezogen.".to_owned()));

        // Changed by its owner it is a request again, now declined.
        let shorter = days(week, add_days(week, 1));
        let v3 = update_leave(&app, &p.member, &id, 2, shorter, None).await.unwrap();
        assert_eq!((v3.version, v3.status), (3, Some(LeaveStatus::Requested)));
        decide_leave(&app, &p.admin, &id, 3, false, " Messe ").await.unwrap();
        let row = get_leave(&app, &p.member, &id).await.unwrap();
        assert_eq!((row.status, row.decision_note.as_str()), (LeaveStatus::Declined, "Messe"));
        let decided = notices(&app, "u-member").await;
        assert_eq!((&decided[1].1["approved"], &decided[1].1["note"]), (&0.into(), &"Messe".into()));

        // The only admin's own is approved at once; a second one has to decide it.
        let own = create_leave(&app, &p.admin, None, range, "").await.unwrap();
        assert_eq!(own.status, Some(LeaveStatus::Approved));
        run(&app, "update memberships set role = 'orgadmin' where user_id = 'u-member'").await;
        let next = days(add_days(week, 7), add_days(week, 7));
        let own = create_leave(&app, &p.admin, None, next, "").await.unwrap();
        assert_eq!(own.status, Some(LeaveStatus::Requested));
        let self_decided = refused(decide_leave(&app, &p.admin, &own.id, 1, true, "").await);
        assert_eq!(self_decided.1, "Den eigenen Antrag entscheidet eine andere Person der Verwaltung.");
    })
    .await;
}

#[tokio::test]
async fn the_balance_carries_the_rest_over() {
    with(async |app: App| {
        let p = people(&app).await;
        let member = Some("u-member");
        let year = year_of(app.zone.today());
        // A Monday to Friday in June last year.
        let june = key_of(year - 1, 6, 10);
        let start = add_days(june, -i32::from(june.weekday().to_monday_zero_offset()));
        create_leave(&app, &p.admin, member, days(start, add_days(start, 6)), "").await.unwrap();

        let balance = async |year| leave_account::year_balance(&app, &p.member, None, year).await.unwrap();
        assert_eq!((balance(year - 1).await.taken, balance(year - 1).await.available), (5.0, 25.0));
        let now = balance(year).await;
        assert_eq!((now.carry_in, now.carry_in_manual, now.entitlement_days), (25.0, false, 30.0));
        assert_eq!(now.available, 55.0);

        // Set by hand, what is not named stays; then back to the computed one.
        let set = async |change| leave_account::set_year(&app, &p.admin, "u-member", year, change).await;
        let by_hand =
            YearChange { carry_in: Some(Some(3.0)), override_note: Some("laut Akte"), ..Default::default() };
        set(by_hand).await.unwrap();
        set(YearChange { override_days: Some(Some(28.0)), ..Default::default() }).await.unwrap();
        let now = balance(year).await;
        assert_eq!((now.carry_in, now.carry_in_manual, now.available), (3.0, true, 31.0));
        assert_eq!(now.r#override.unwrap().note, "laut Akte");
        set(YearChange { carry_in: Some(None), override_days: Some(None), ..Default::default() })
            .await
            .unwrap();
        assert_eq!(balance(year).await.available, 55.0);

        let new =
            |year, date| NewAdjustment { year, kind: AdjustmentKind::Correction, days: -2.0, date, note: "" };
        let id = leave_account::add_adjustment(&app, &p.admin, "u-member", new(year, None)).await.unwrap();
        assert_eq!(balance(year).await.available, 53.0);
        let wrong_year =
            leave_account::add_adjustment(&app, &p.admin, "u-member", new(year, Some(start))).await;
        assert_eq!(refused(wrong_year).1, "Das Datum liegt nicht im Urlaubsjahr.");

        // The accounts are the administration's, of its own organisation.
        for stranger in [&p.member, &p.other_admin] {
            let add = leave_account::add_adjustment(&app, stranger, "u-member", new(year, None)).await;
            assert_eq!(refused(add).0, Kind::Forbidden);
            assert!(leave_account::delete_adjustment(&app, stranger, &id).await.is_err());
        }
        assert!(leave_account::year_balance(&app, &p.member, Some("u-admin"), year).await.is_err());
        leave_account::delete_adjustment(&app, &p.admin, &id).await.unwrap();
        assert_eq!(balance(year).await.available, 55.0);
    })
    .await;
}

#[tokio::test]
async fn the_next_employer_deducts_what_the_last_one_gave() {
    with(async |app: App| {
        let p = seed_people(&app).await;
        let member = Some("u-member");
        // Employed by April, away in May, back from June on.
        let contract = async |id: &str, from: &str, hours: f64| {
            db::query(
                "insert into work_time_contracts (id, user_id, org_id, valid_from, weekly_hours_target,
                   leave_days_per_year, created_at) values ($1, 'u-member', 'org-one', $2, $3, 24, 0)",
            )
            .bind(id)
            .bind(app.zone.start_of(from.parse().unwrap()))
            .bind(hours)
            .execute(&app.db)
            .await
            .unwrap();
        };
        contract("a", "2024-01-01", 40.0).await;
        contract("b", "2025-05-01", 0.0).await;
        contract("c", "2025-06-01", 40.0).await;
        let day = |s: &str| s.parse::<Date>().unwrap();
        create_leave(&app, &p.admin, member, days(day("2025-03-10"), day("2025-03-14")), "").await.unwrap();
        let payout = NewAdjustment {
            year: 2025,
            kind: AdjustmentKind::Payout,
            days: -2.0,
            date: Some(day("2025-04-30")),
            note: "",
        };
        leave_account::add_adjustment(&app, &p.admin, "u-member", payout).await.unwrap();

        let start = day("2025-06-01");
        let propose =
            async || leave_account::propose_previous_employer(&app, &p.admin, member, start).await.unwrap();
        let proposal = propose().await;
        assert_eq!((proposal.proposed, proposal.recorded, proposal.employments.len()), (7.0, None, 1));
        let set =
            async |days| leave_account::set_previous_employer(&app, &p.admin, member, start, days).await;
        set(6.0).await.unwrap();
        set(7.0).await.unwrap();
        assert_eq!(propose().await.recorded, Some(7.0), "replaced, not added");

        let certificate = async |start| {
            leave_account::leave_certificate(&app, &p.admin, member, 2025, start).await.unwrap()
        };
        let last = certificate(None).await;
        assert_eq!((last.person.as_str(), last.organization.as_str()), ("Mia Member", "Erste GmbH"));
        assert_eq!((last.employments.len(), last.employment.unwrap().start), (2, start));
        let first = certificate(Some(day("2024-01-01"))).await.employment.unwrap();
        assert_eq!((first.granted, first.paid_out, first.to), (5.0, 2.0, day("2025-04-30")));
        set(0.0).await.unwrap();
        assert_eq!(propose().await.recorded, None);
        let own = leave_account::leave_certificate(&app, &p.member, None, 2025, None).await;
        assert_eq!(refused(own).1, "Urlaubskonten pflegt die Verwaltung der Organisation.");
    })
    .await;
}

#[tokio::test]
async fn the_team_sees_who_is_away_but_not_why() {
    with(async |app: App| {
        let p = people(&app).await;
        let week = monday(&app, 3);
        let at = |n: i32| app.zone.midnight_of(add_days(week, n));
        db::query(
            "insert into work_absences (id, org_id, user_id, date, type, half_day, created_at)
             values ('abs-1', 'org-one', 'u-admin', $1, 'sick', true, 0)",
        )
        .bind(at(0))
        .execute(&app.db)
        .await
        .unwrap();
        db::query(
            "insert into special_days (id, org_id, user_id, kind, date_from, date_to, note, created_at) values
               ('sd-1', 'org-one', null, 'closure', $1, $1, 'Brücke', 0),
               ('sd-2', 'org-one', 'u-admin', 'holiday', $2, $2, 'Privat', 0)",
        )
        .bind(at(1))
        .bind(at(2))
        .execute(&app.db)
        .await
        .unwrap();
        let thursday = add_days(week, 3);
        create_leave(&app, &p.member, None, days(thursday, thursday), "geheim").await.unwrap();
        create_leave(&app, &p.admin, None, days(add_days(week, 4), add_days(week, 4)), "privat")
            .await
            .unwrap();

        let month = async |who| team_leave(&app, who, week, add_days(week, 6)).await.unwrap();
        let kinds = |team: &leave_requests::TeamLeave, id: &str| {
            let member = team.members.iter().find(|m| m.id == id).unwrap();
            member.days.iter().map(|d| (d.key, d.kind, d.half)).collect::<Vec<_>>()
        };
        let tuesday = add_days(week, 1);
        let seen = month(&p.member).await;
        assert!(!seen.see_reasons && !seen.approver);
        let mia = [(tuesday, TeamDayKind::Closure, false), (thursday, TeamDayKind::Requested, false)];
        assert_eq!(kinds(&seen, "u-member"), mia);
        assert_eq!(kinds(&seen, "u-admin")[0], (week, TeamDayKind::Away, true));
        assert_eq!(kinds(&month(&p.admin).await, "u-admin")[0], (week, TeamDayKind::Sick, true));
        assert_eq!(seen.header[1].closure, Some(("Brücke".to_owned(), false)));
        assert_eq!(month(&p.admin).await.header[2].holiday, None, "a personal one is not everybody's");
        assert_eq!(seen.header.iter().map(|d| d.away).collect::<Vec<_>>(), [1, 2, 0, 0, 1, 0, 0]);
        assert_eq!(seen.leaves.iter().map(|l| l.note.as_str()).collect::<Vec<_>>(), ["geheim", ""]);

        let long = team_leave(&app, &p.member, week, add_days(week, 62)).await;
        assert_eq!(refused(long).1, "Höchstens zwei Monate auf einmal.");
    })
    .await;
}

#[tokio::test]
async fn a_closure_beyond_the_account_tells_person_and_admins_once() {
    with(async |app: App| {
        people(&app).await;
        run(&app, "update work_time_contracts set leave_days_per_year = 2 where user_id = 'u-member'").await;
        let year = year_of(app.zone.today()) + 1;
        // Carried over: 2 days of this year (none tracked before) and 2 of the next.
        let (from, to) = (key_of(year, 7, 1), key_of(year, 7, 14));
        db::query(
            "insert into special_days (id, org_id, kind, date_from, date_to, note, created_at)
             values ('sd-1', 'org-one', 'closure', $1, $2, '', 0)",
        )
        .bind(app.zone.midnight_of(from))
        .bind(app.zone.midnight_of(to))
        .execute(&app.db)
        .await
        .unwrap();
        let closure = leave_requests::Closure { id: "sd-1", user_id: None, from, to, yearly: false };
        for _ in 0..2 {
            leave_requests::notify_closure_shortfall(&app, "org-one", closure).await.unwrap();
        }
        let member = notices(&app, "u-member").await;
        assert_eq!(member.len(), 1);
        assert_eq!((member[0].0.as_str(), &member[0].1["year"]), ("leave.negativeBalance", &year.into()));
        let admin = notices(&app, "u-admin").await;
        assert_eq!(admin.len(), 1, "their own account covers it");
        assert_eq!(admin[0].1["name"], "Mia Member");
        assert_eq!(admin[0].1["days"], member[0].1["days"]);
        assert!(notices(&app, "u-other").await.is_empty());
    })
    .await;
}
