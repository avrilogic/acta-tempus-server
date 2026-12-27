//! What costs money when it is wrong: booked time is neither lost nor booked
//! twice, nobody writes over a newer state, and an undo takes back exactly what
//! it names.
#![allow(clippy::unwrap_used, clippy::expect_used, reason = "test code: a panic is the failed test")]

use std::time::Duration;

use acta_platform::db::{self, FromRow, Json};
use acta_platform::storage::document_key;
use acta_platform::testdb::{People, seed_people, with};
use acta_platform::zone::Zone;
use acta_platform::{Actor, App, Kind, Result, now_ms};
use acta_rules::agent::AgentReason;
use acta_rules::i18n::Text;
use acta_rules::masterdata::{ActivityInput, CustomerInput, MasterDataEntity, ProjectInput};
use acta_rules::worktime::segments::RunState;
use jiff::civil::date;
use tokio::sync::watch;
use tokio::time::timeout;

use crate::agent_timer::TimerOpKind;
use crate::entries::{self, Booking};
use crate::entries_query::{Dimension, EntryFilter, load_spent_by_project, summarize_entries};
use crate::entry_history::{Skipped, description_by_agent, revert_agent_day, revert_operation};
use crate::entry_store::{
    EntryPatch, EntryRow, NewEntry, UpdateOptions, Writer, create_entries, entry_columns, update_entry,
};
use crate::master_data::{self, load_master_data, write_master_data};
use crate::master_data_history::{revert_master_data_operation, row_history};
use crate::pb;
use crate::rpc::Live;
use crate::rule;
use crate::timer::{self, Task};
use crate::timer_booking::{TimerData, TimerPatch, TimerRow, WhichTimer, put_timer};

const MINUTE: i64 = 60_000;
const HOUR: i64 = 60 * MINUTE;

#[derive(Debug, FromRow, PartialEq)]
struct Change {
    entry_id: String,
    kind: String,
    via: String,
    org_id: String,
}

async fn changes(app: &App) -> Vec<Change> {
    db::query_as("select entry_id, kind, via, org_id from entry_changes order by seq")
        .fetch_all(&app.db)
        .await
        .unwrap()
}

async fn stored(app: &App) -> Vec<EntryRow> {
    let sql = concat!("select ", entry_columns!("e"), " from time_entries e order by e.started_at, e.id");
    db::query_as(sql).fetch_all(&app.db).await.unwrap()
}

fn booking(p: &People, started_at: i64, duration_sec: i32) -> Booking {
    Booking {
        id: None,
        project_id: p.project_id.clone(),
        activity_id: Some(p.activity_id.clone()),
        started_at: Some(started_at),
        duration_sec,
        description: "Text".into(),
        billable: true,
    }
}

fn task(project_id: &str) -> Task {
    Task { project_id: project_id.into(), activity_id: None, description: "Neu".into(), billable: None }
}

fn agent(me: &Actor) -> Writer {
    Writer::new(Some(&me.id), "mcp/test")
}

/// The kind of a refusal of the app.
fn refused<T>(done: Result<T>) -> Kind {
    done.err().and_then(|e| e.kind()).expect("a refusal")
}

/// The rule an error carries.
fn broken<T>(done: Result<T>) -> AgentReason {
    rule(&done.err().expect("a broken rule")).expect("a broken rule").reason
}

/// A second project of the first organisation.
async fn second_project(app: &App, p: &People) -> String {
    let input = ProjectInput { title: Some("Projekt Zwei"), ..ProjectInput::default() };
    write_master_data(app, &p.org_id, &Writer::app(&p.admin.id), async |w| {
        Ok(master_data::create_project(w, &input).await?.id)
    })
    .await
    .unwrap()
}

/// A timer that ran `segments`, and since the last number again.
async fn running(app: &App, p: &People, segments: &[(i64, i64)], since: i64) -> TimerRow {
    let data = TimerData {
        project_id: p.project_id.clone(),
        activity_id: Some(p.activity_id.clone()),
        description: "Läuft".into(),
        billable: None,
        state: RunState::Running,
        started_at: segments.first().map_or(since, |s| s.0),
        segment_started_at: Some(since),
        accumulated_ms: segments.iter().map(|(start, end)| end - start).sum(),
        segments: segments.to_vec(),
    };
    put_timer(&app.db, &p.member.id, &p.org_id, &data, None, false).await.unwrap().unwrap()
}

#[tokio::test]
async fn two_devices_stop_one_timer_and_book_it_once() {
    with(async |app: App| {
        let p = seed_people(&app).await;
        let row = running(&app, &p, &[], now_ms() - HOUR).await;
        let (a, b) = tokio::join!(
            timer::stop(&app, &p.member, row.version),
            timer::stop(&app, &p.member, row.version)
        );
        let (booked, late) = if a.is_ok() { (a, b) } else { (b, a) };
        assert_eq!(booked.unwrap().len(), 1);
        assert_eq!(refused(late), Kind::Conflict);
        let entries = stored(&app).await;
        assert_eq!(entries.len(), 1);
        assert!((3600..3605).contains(&entries[0].duration_sec));
        assert_eq!(changes(&app).await.len(), 1);
        assert!(timer::get(&app, &p.member).await.unwrap().is_none());
    })
    .await;
}

#[tokio::test]
async fn pauses_stay_gaps() {
    with(async |app: App| {
        let p = seed_people(&app).await;
        let start = (now_ms() - 3 * HOUR) / 1000 * 1000;
        let first = (start, start + 30 * MINUTE);
        let row = running(&app, &p, &[first], start + HOUR).await;
        // Paused and resumed on the way: the finished segment joins the list.
        let paused = timer::pause(&app, &p.member, row.version).await.unwrap();
        assert_eq!(
            (paused.state.0, paused.segments.len(), paused.segment_started_at),
            (RunState::Paused, 2, None)
        );
        assert_eq!(refused(timer::pause(&app, &p.member, paused.version).await), Kind::Conflict);
        let row = timer::resume(&app, &p.member, paused.version).await.unwrap();

        // A later start moves the first segment only.
        let moved = timer::update(&app, &p.member, row.version, TimerPatch::default(), Some(start + MINUTE));
        let row = moved.await.unwrap();
        assert_eq!(row.segments[0], (start + MINUTE, start + 30 * MINUTE));

        let entries = timer::stop(&app, &p.member, row.version).await.unwrap();
        // The last segment is shorter than a second and is no entry.
        assert_eq!(entries.len(), 2);
        assert_eq!((entries[0].started_at, entries[0].duration_sec), (start + MINUTE, 29 * 60));
        assert_eq!(entries[1].started_at, start + HOUR);
        assert!((7200..7205).contains(&entries[1].duration_sec));
        assert!(entries.iter().all(|e| e.billable && e.date.0 == e.started_at && e.version == 1));
        let logged = changes(&app).await;
        assert_eq!(logged.len(), 2);
        assert!(logged.iter().all(|c| c.kind == "created" && c.via == "timer" && c.org_id == p.org_id));
    })
    .await;
}

#[tokio::test]
async fn a_switch_leaves_no_gap_and_its_undo_restores_the_timer() {
    with(async |app: App| {
        let p = seed_people(&app).await;
        let other = second_project(&app, &p).await;
        let start = now_ms() - HOUR;
        let before = running(&app, &p, &[(start, start + 10 * MINUTE)], start + 20 * MINUTE).await;
        let (row, entries) = timer::switch(&app, &p.member, before.version, task(&other)).await.unwrap();
        assert_eq!(row.project_id, other);
        let last = entries.last().unwrap();
        assert_eq!(last.started_at + i64::from(last.duration_sec) * 1000, row.started_at);
        assert_eq!(entries.len(), 2);
        let stale = timer::switch(&app, &p.member, before.version, task(&p.project_id)).await;
        assert_eq!(refused(stale), Kind::Conflict);

        let restored = timer::undo_switch(&app, &p.member, row.version).await.unwrap();
        assert_eq!(restored.data(), before.data());
        assert!(stored(&app).await.is_empty());
        let logged = changes(&app).await;
        let kinds: Vec<&str> = logged.iter().map(|c| c.kind.as_str()).collect();
        assert_eq!(kinds, ["created", "created", "deleted", "deleted"]);
        // Only once.
        let again = timer::undo_switch(&app, &p.member, restored.version).await;
        assert_eq!(refused(again), Kind::Conflict);

        // A booked entry that changed since stays, and so does the new timer.
        let (row, entries) = timer::switch(&app, &p.member, restored.version, task(&other)).await.unwrap();
        let patch = EntryPatch { description: Some("Von Hand".into()), ..EntryPatch::default() };
        entries::update(&app, &p.member, &entries[0].id, patch, None).await.unwrap();
        assert_eq!(refused(timer::undo_switch(&app, &p.member, row.version).await), Kind::Conflict);
        assert_eq!(stored(&app).await.len(), 2);
        assert_eq!(timer::get(&app, &p.member).await.unwrap().unwrap().project_id, other);

        // The project that runs: an edit, nothing is booked.
        let (row, entries) = timer::switch(&app, &p.member, row.version, task(&other)).await.unwrap();
        assert!(entries.is_empty() && row.undo.is_none());
    })
    .await;
}

#[tokio::test]
async fn the_timer_refuses_what_it_cannot_book() {
    with(async |app: App| {
        let p = seed_people(&app).await;
        let start = |at| timer::start(&app, &p.member, task(&p.project_id), at);
        assert_eq!(refused(start(Some(now_ms() + HOUR)).await), Kind::Invalid);
        assert_eq!(refused(start(Some(now_ms() - 25 * HOUR)).await), Kind::Invalid);
        let row = start(Some(now_ms() - HOUR)).await.unwrap();
        assert_eq!(refused(start(None).await), Kind::Conflict);
        let foreign = timer::start(&app, &p.other_admin, task(&p.project_id), None).await;
        assert_eq!(refused(foreign), Kind::Forbidden);
        let patch = TimerPatch { billable: Some(Some(false)), ..TimerPatch::default() };
        let stale = timer::update(&app, &p.member, row.version + 1, patch.clone(), None).await;
        assert_eq!(refused(stale), Kind::Conflict);
        let row = timer::update(&app, &p.member, row.version, patch, None).await.unwrap();
        assert_eq!((row.billable, row.description.as_str()), (Some(false), "Neu"));
        // The clock-out takes only the timer of its organisation.
        let mut conn = app.db.acquire().await.unwrap();
        let which = WhichTimer { user_id: &p.member.id, org_id: Some(&p.other_org_id), version: None };
        assert!(which.take(&mut conn).await.unwrap().is_none());
    })
    .await;
}

#[tokio::test]
async fn a_stale_version_and_strangers_change_nothing() {
    with(async |app: App| {
        let p = seed_people(&app).await;
        let id = entries::create(&app, &p.member, booking(&p, 1_700_000_000_000, 600)).await.unwrap();
        let patch = |text: &str| EntryPatch { description: Some(text.into()), ..EntryPatch::default() };
        entries::update(&app, &p.member, &id, patch("Eins"), Some(1)).await.unwrap();
        let before = (stored(&app).await, changes(&app).await);

        let stale = entries::update(&app, &p.member, &id, patch("Zwei"), Some(1)).await;
        assert_eq!(refused(stale), Kind::Conflict);
        let foreign = entries::update(&app, &p.other_admin, &id, patch("Drei"), None).await;
        assert_eq!(refused(foreign), Kind::NotFound);
        assert_eq!(refused(entries::delete(&app, &p.other_admin, &id).await), Kind::NotFound);
        assert_eq!(refused(entries::history(&app, &p.other_admin, &id).await), Kind::NotFound);
        let to_foreign = EntryPatch { project_id: Some("p-none".into()), ..EntryPatch::default() };
        assert_eq!(refused(entries::update(&app, &p.member, &id, to_foreign, None).await), Kind::Forbidden);
        assert_eq!((stored(&app).await, changes(&app).await), before);

        // A member may not change a colleague's, an admin may, and the owner hears of it.
        let theirs = entries::create(&app, &p.admin, booking(&p, 1_700_000_000_000, 600)).await.unwrap();
        let colleague = entries::update(&app, &p.member, &theirs, patch("Vier"), None).await;
        assert_eq!(refused(colleague), Kind::Forbidden);
        assert_eq!(refused(entries::delete(&app, &p.member, &theirs).await), Kind::Forbidden);
        entries::update(&app, &p.admin, &id, patch("Fünf"), None).await.unwrap();
        entries::delete(&app, &p.admin, &id).await.unwrap();
        let told: Vec<String> =
            db::query_scalar("select type from notifications where user_id = $1 order by created_at, id")
                .bind(&p.member.id)
                .fetch_all(&app.db)
                .await
                .unwrap();
        assert_eq!(told.len(), 2);

        // Sending the same id again books once; it is not somebody else's to use.
        let own = Booking { id: Some("e-client".into()), ..booking(&p, 1_700_000_000_000, 60) };
        entries::create(&app, &p.member, own).await.unwrap();
        let again = Booking { id: Some("e-client".into()), ..booking(&p, 1_700_000_000_000, 60) };
        assert_eq!(entries::create(&app, &p.member, again).await.unwrap(), "e-client");
        let taken = Booking { id: Some("e-client".into()), ..booking(&p, 1_700_000_000_000, 60) };
        assert_eq!(refused(entries::create(&app, &p.admin, taken).await), Kind::Conflict);

        // One change row per write, none for the refused ones.
        let kinds: Vec<(String, String)> =
            changes(&app).await.into_iter().map(|c| (c.entry_id, c.kind)).collect();
        let row = |id: &str, kind: &str| (id.to_owned(), kind.to_owned());
        assert_eq!(
            kinds,
            [
                row(&id, "created"),
                row(&id, "updated"),
                row(&theirs, "created"),
                row(&id, "updated"),
                row(&id, "deleted"),
                row("e-client", "created"),
            ]
        );
    })
    .await;
}

#[tokio::test]
async fn an_entry_belongs_to_the_day_of_its_start() {
    with(async |app: App| {
        let p = seed_people(&app).await;
        // Clocks go back on this Sunday: it has 25 hours.
        let sunday = date(2026, 10, 25);
        let (from, to) = (app.zone.start_of(sunday), app.zone.start_of(Zone::next(sunday)));
        assert_eq!(to - from, 25 * HOUR);
        let id = entries::create(&app, &p.member, booking(&p, from - 30 * MINUTE, 600)).await.unwrap();
        let listed = async || entries::list(&app, &p.member, from, to).await.unwrap();
        assert!(listed().await.is_empty());

        for start in [from, from + 3 * HOUR + 30 * MINUTE, to - 30 * MINUTE] {
            let patch = EntryPatch { started_at: Some(start), ..EntryPatch::default() };
            entries::update(&app, &p.member, &id, patch, None).await.unwrap();
            let day = listed().await;
            assert_eq!((day.len(), day[0].entry.started_at, day[0].entry.date.0), (1, start, start));
            assert_eq!(app.zone.date_of(day[0].entry.date.0), sunday);
            let sums = summarize_entries(
                &app.db,
                &app.zone,
                &p.member,
                EntryFilter::default(),
                &[Dimension::Day, Dimension::Person, Dimension::Project, Dimension::Activity],
            );
            let sums = sums.await.unwrap();
            assert_eq!(sums[0].day.as_deref(), Some("2026-10-25"));
            assert_eq!((sums.len(), sums[0].duration_sec, sums[0].billable_sec), (1, 600, 600));
        }
        let patch = EntryPatch { started_at: Some(to), ..EntryPatch::default() };
        entries::update(&app, &p.member, &id, patch, None).await.unwrap();
        assert!(listed().await.is_empty());
        assert_eq!(refused(entries::list(&app, &p.member, from, from).await), Kind::Invalid);
        assert_eq!(refused(entries::list(&app, &p.member, from, from + 44 * 24 * HOUR).await), Kind::Invalid);
    })
    .await;
}

#[tokio::test]
async fn sums_are_of_what_the_person_may_see() {
    with(async |app: App| {
        let p = seed_people(&app).await;
        entries::create(&app, &p.member, booking(&p, 1_700_000_000_000, 100)).await.unwrap();
        let unbilled = Booking { billable: false, ..booking(&p, 1_700_000_100_000, 200) };
        entries::create(&app, &p.admin, unbilled).await.unwrap();
        let of = async |me: &Actor, mine: bool| {
            let filter = EntryFilter { mine, ..EntryFilter::default() };
            summarize_entries(&app.db, &app.zone, me, filter, &[Dimension::Project]).await.unwrap()
        };
        let all = of(&p.admin, false).await;
        assert_eq!((all[0].count, all[0].duration_sec, all[0].billable_sec), (2, 300, 100));
        assert_eq!(of(&p.admin, true).await[0].duration_sec, 200);
        assert_eq!(of(&p.member, false).await[0].duration_sec, 100);
        assert!(of(&p.other_admin, false).await.is_empty());
        let spent = load_spent_by_project(&app.db, &p.org_id).await.unwrap();
        assert_eq!(spent, [(p.project_id.clone(), 300)]);

        let page = entries::of_project(&app, &p.member, &p.project_id, Some(1)).await.unwrap();
        assert_eq!((page.entries.len(), page.people.len(), page.spent_sec), (1, 1, 300));
        let page = entries::of_project(&app, &p.admin, &p.project_id, Some(1)).await.unwrap();
        assert_eq!((page.entries[0].entry.duration_sec, page.people.len()), (200, 2));
        let foreign = entries::of_project(&app, &p.other_admin, &p.project_id, None).await;
        assert_eq!(refused(foreign.map(|_| ())), Kind::NotFound);
    })
    .await;
}

/// An activity of the second organisation.
async fn foreign_activity(app: &App, p: &People) -> String {
    db::query("insert into activities (id, org_id, name) values ('a-two', $1, 'Fremd')")
        .bind(&p.other_org_id)
        .execute(&app.db)
        .await
        .unwrap();
    "a-two".into()
}

#[tokio::test]
async fn an_entry_takes_only_an_activity_of_its_organisation_and_no_negative_time() {
    with(async |app: App| {
        let p = seed_people(&app).await;
        let me = &p.member;
        let foreign = foreign_activity(&app, &p).await;
        let at = 1_700_000_000_000;

        let new = Booking { activity_id: Some(foreign.clone()), ..booking(&p, at, 600) };
        assert_eq!(refused(entries::create(&app, me, new).await), Kind::Forbidden);
        assert_eq!(refused(entries::create(&app, me, booking(&p, at, -1)).await), Kind::Invalid);
        assert!(stored(&app).await.is_empty());

        let id = entries::create(&app, me, booking(&p, at, 600)).await.unwrap();
        let change = async |patch: EntryPatch| entries::update(&app, me, &id, patch, None).await;
        let activity = |id: Option<&str>| EntryPatch {
            activity_id: Some(id.map(str::to_owned)),
            description: Some("Neu".into()),
            ..EntryPatch::default()
        };
        assert_eq!(refused(change(activity(Some(&foreign))).await), Kind::Forbidden);
        let negative = EntryPatch { duration_sec: Some(-600), ..EntryPatch::default() };
        assert_eq!(refused(change(negative).await), Kind::Invalid);
        assert_eq!(stored(&app).await[0].version, 1);
        change(activity(None)).await.unwrap();
        change(activity(Some(&p.activity_id))).await.unwrap();

        // One from before this check: the app sends every field along.
        db::query("update time_entries set activity_id = $1, duration_sec = -5")
            .bind(&foreign)
            .execute(&app.db)
            .await
            .unwrap();
        change(EntryPatch { duration_sec: Some(-5), ..activity(Some(&foreign)) }).await.unwrap();
        assert_eq!(stored(&app).await[0].activity_id.as_deref(), Some("a-two"));
    })
    .await;
}

#[tokio::test]
async fn the_timer_takes_only_an_activity_of_its_organisation() {
    with(async |app: App| {
        let p = seed_people(&app).await;
        let me = &p.member;
        let foreign = foreign_activity(&app, &p).await;
        let on = |project_id: &str, activity_id: &str| Task {
            activity_id: Some(activity_id.to_owned()),
            ..task(project_id)
        };

        assert_eq!(refused(timer::start(&app, me, on(&p.project_id, &foreign), None).await), Kind::Forbidden);
        let row = timer::start(&app, me, on(&p.project_id, &p.activity_id), None).await.unwrap();

        let patch = |id: &str| TimerPatch { activity_id: Some(Some(id.to_owned())), ..TimerPatch::default() };
        let changed = timer::update(&app, me, row.version, patch(&foreign), None).await;
        assert_eq!(refused(changed), Kind::Forbidden);
        let row = timer::update(&app, me, row.version, patch(&p.activity_id), None).await.unwrap();

        let second = second_project(&app, &p).await;
        for project_id in [&p.project_id, &second] {
            let switched = timer::switch(&app, me, row.version, on(project_id, &foreign)).await;
            assert_eq!(refused(switched), Kind::Forbidden);
        }
        timer::switch(&app, me, row.version, on(&second, &p.activity_id)).await.unwrap();
    })
    .await;
}

/// Books as an agent and returns operation and entry.
async fn agent_books(app: &App, p: &People, started_at: i64) -> (String, EntryRow) {
    let entry = NewEntry {
        id: None,
        user_id: p.member.id.clone(),
        project_id: p.project_id.clone(),
        activity_id: None,
        started_at,
        duration_sec: 600,
        description: "Vom Agenten".into(),
        billable: true,
        transferred: false,
    };
    let mut tx = app.db.begin().await.unwrap();
    let mut done = create_entries(&mut tx, vec![entry], &agent(&p.member), None).await.unwrap();
    tx.commit().await.unwrap();
    (done.operation_id, done.entries.remove(0))
}

async fn agent_changes(app: &App, p: &People, id: &str, patch: EntryPatch) -> String {
    let mut tx = app.db.begin().await.unwrap();
    let done = update_entry(&mut tx, id, &patch, &agent(&p.member), UpdateOptions::default()).await.unwrap();
    tx.commit().await.unwrap();
    done.operation_id
}

#[tokio::test]
async fn an_operation_is_taken_back_unless_its_entry_changed_since() {
    with(async |app: App| {
        let p = seed_people(&app).await;
        let me = &p.member;
        let id = entries::create(&app, me, booking(&p, 1_700_000_000_000, 600)).await.unwrap();
        let original = stored(&app).await.remove(0);
        let patch = EntryPatch {
            description: Some("Agent".into()),
            activity_id: Some(None),
            started_at: Some(1_700_100_000_000),
            ..EntryPatch::default()
        };
        let op = agent_changes(&app, &p, &id, patch.clone()).await;
        let marked = stored(&app).await.remove(0);
        assert_eq!(marked.agent_via.as_deref(), Some("mcp/test"));
        assert!(description_by_agent(&app.db, &marked).await.unwrap());
        let history = entries::history(&app, me, &id).await.unwrap();
        let revertible: Vec<bool> = history.iter().map(|h| h.revertible).collect();
        assert_eq!(revertible, [true, false]);
        assert_eq!(history[0].actor_name.as_deref(), Some("Mia Member"));

        // Not a stranger's to take back.
        assert_eq!(refused(entries::revert(&app, &p.other_admin, &op).await), Kind::NotFound);
        let done = entries::revert(&app, me, &op).await.unwrap();
        assert_eq!((done.entries.len(), done.removed.len()), (1, 0));
        let back = stored(&app).await.remove(0);
        // As before but for the version, which only goes up.
        assert_eq!(back, EntryRow { version: 3, ..original });
        assert_eq!(changes(&app).await.len(), 3);

        let op = agent_changes(&app, &p, &id, patch).await;
        let by_hand = EntryPatch { duration_sec: Some(60), ..EntryPatch::default() };
        entries::update(&app, me, &id, by_hand, None).await.unwrap();
        let before = stored(&app).await;
        let e = entries::revert(&app, me, &op).await.err().unwrap();
        assert_eq!((e.kind(), e.to_string()), (Some(Kind::Conflict), format!("changed_since:{id}")));
        assert_eq!(stored(&app).await, before);

        // What it created goes; what is deleted never comes back.
        let (op, entry) = agent_books(&app, &p, 1_700_000_000_000).await;
        assert_eq!(entries::revert(&app, me, &op).await.unwrap().removed, [entry.id]);
        assert_eq!(refused(entries::revert(&app, me, &op).await), Kind::Conflict);
        let own: String = db::query_scalar("select op_id from entry_changes where via = 'app' limit 1")
            .fetch_one(&app.db)
            .await
            .unwrap();
        assert_eq!(refused(entries::revert(&app, me, &own).await), Kind::NotFound);
    })
    .await;
}

#[tokio::test]
async fn an_undo_takes_the_files_of_the_agent_along_but_no_others() {
    with(async |app: App| {
        let p = seed_people(&app).await;
        let attach = async |entry: &str, doc: &str, key: Option<&str>| {
            app.storage.put(&document_key(doc), "jpg".into(), "image/jpeg").await.unwrap();
            db::query(
                "insert into documents (id, entry_id, org_id, user_id, filename, mime_type, size, created_at, key_id)
                 values ($1, $2, $3, $4, 'bild.jpg', 'image/jpeg', 3, 0, $5)",
            )
            .bind(doc)
            .bind(entry)
            .bind(&p.org_id)
            .bind(&p.member.id)
            .bind(key)
            .execute(&app.db)
            .await
            .unwrap();
        };
        let kept = async |doc: &str| app.storage.get(&document_key(doc)).await.unwrap().is_some();
        db::query(
            "insert into api_keys (id, user_id, org_id, name, lookup, secret_hash, scopes, write_window_days,
                                   expires_at, created_at)
             values ('key', $1, $2, 'Laptop', 'aa', '-', '[]', 14, 0, 0)",
        )
        .bind(&p.member.id)
        .bind(&p.org_id)
        .execute(&app.db)
        .await
        .unwrap();

        let (op, entry) = agent_books(&app, &p, 1_700_000_000_000).await;
        attach(&entry.id, "doc-agent", Some("key")).await;
        assert_eq!(entries::revert(&app, &p.member, &op).await.unwrap().removed, [entry.id]);
        assert!(!kept("doc-agent").await);

        let (op, entry) = agent_books(&app, &p, 1_700_000_000_000).await;
        attach(&entry.id, "doc-agent", Some("key")).await;
        attach(&entry.id, "doc-person", None).await;
        assert_eq!(refused(entries::revert(&app, &p.member, &op).await), Kind::Conflict);
        assert!(kept("doc-agent").await && kept("doc-person").await);
    })
    .await;
}

#[tokio::test]
async fn a_day_of_an_agent_is_taken_back_but_for_what_clashes() {
    with(async |app: App| {
        let p = seed_people(&app).await;
        let day = date(2026, 12, 1);
        let start = app.zone.start_of(day) + 9 * HOUR;
        let (_, first) = agent_books(&app, &p, start).await;
        let (_, touched) = agent_books(&app, &p, start + HOUR).await;
        let (_, next_day) = agent_books(&app, &p, start + 24 * HOUR).await;
        let by_hand = EntryPatch { duration_sec: Some(60), ..EntryPatch::default() };
        entries::update(&app, &p.member, &touched.id, by_hand, None).await.unwrap();

        let (reverted, skipped) = revert_agent_day(&app, &p.member, day).await.unwrap();
        let clash = Skipped { entry_id: touched.id.clone(), reason: AgentReason::ChangedSince };
        assert_eq!((reverted, skipped), (1, vec![clash]));
        let left: Vec<String> = stored(&app).await.into_iter().map(|e| e.id).collect();
        assert_eq!(left, [touched.id, next_day.id]);
        assert!(!left.contains(&first.id));
    })
    .await;
}

#[tokio::test]
async fn an_agents_stop_is_taken_back_with_the_timer() {
    with(async |app: App| {
        let p = seed_people(&app).await;
        let row = running(&app, &p, &[], now_ms() - HOUR).await;
        let mut tx = app.db.begin().await.unwrap();
        let which = WhichTimer { user_id: &p.member.id, ..WhichTimer::default() };
        let taken = which.take(&mut tx).await.unwrap().unwrap();
        let writer = agent(&p.member);
        crate::timer_booking::book_timer(&mut tx, &taken, now_ms(), true, &writer, Some("op-stop"))
            .await
            .unwrap();
        db::query(
            "insert into agent_timer_ops (op_id, user_id, org_id, kind, previous, after_version, at)
             values ('op-stop', $1, $2, $3, $4, null, $5)",
        )
        .bind(&p.member.id)
        .bind(&p.org_id)
        .bind(TimerOpKind::Stop.as_str())
        .bind(Json(taken.data()))
        .bind(now_ms())
        .execute(&mut *tx)
        .await
        .unwrap();
        tx.commit().await.unwrap();

        // While another timer runs, everything stays.
        let other = timer::start(&app, &p.member, task(&p.project_id), None).await.unwrap();
        assert_eq!(refused(entries::revert(&app, &p.member, "op-stop").await), Kind::Conflict);
        assert_eq!(stored(&app).await.len(), 1);
        timer::stop(&app, &p.member, other.version).await.unwrap();

        let done = entries::revert(&app, &p.member, "op-stop").await.unwrap();
        assert!(done.timer && done.removed.len() == 1);
        let back = timer::get(&app, &p.member).await.unwrap().unwrap();
        assert_eq!(back.data(), row.data());
    })
    .await;
}

#[tokio::test]
async fn a_budget_alert_comes_once() {
    with(async |app: App| {
        let p = seed_people(&app).await;
        let budget = ProjectInput { budget_hours: Some(1.0), ..ProjectInput::default() };
        write_master_data(&app, &p.org_id, &Writer::app(&p.admin.id), async |w| {
            master_data::update_project(w, &p.project_id, &budget).await
        })
        .await
        .unwrap();
        let keys = async || -> Vec<String> {
            db::query_scalar("select dedupe_key from notifications order by created_at, id")
                .fetch_all(&app.db)
                .await
                .unwrap()
        };
        for (seconds, expected) in [(2000, 0), (1000, 1), (10, 1), (600, 2)] {
            entries::create(&app, &p.member, booking(&p, 1_700_000_000_000, seconds)).await.unwrap();
            assert_eq!(keys().await.len(), expected);
        }
        assert_eq!(keys().await[1], "budget:p-one:1:100");
    })
    .await;
}

#[tokio::test]
async fn an_agent_creates_no_duplicate() {
    with(async |app: App| {
        let p = seed_people(&app).await;
        let of = async |entity, name: &str, customer: Option<&str>| {
            let mut tx = app.db.begin().await.unwrap();
            let writer = agent(&p.admin);
            let mut w = master_data::md_write(&mut tx, &p.org_id, &writer);
            master_data::assert_no_duplicate(&mut w, entity, name, customer).await
        };
        assert_eq!(broken(of(MasterDataEntity::Customer, " kundin ag ", None).await), AgentReason::Duplicate);
        assert_eq!(broken(of(MasterDataEntity::Activity, "ENTWICKLUNG", None).await), AgentReason::Duplicate);
        let title = "projekt eins";
        let same = of(MasterDataEntity::Project, title, Some(&p.customer_id)).await;
        assert_eq!(broken(same), AgentReason::Duplicate);
        // Another customer's project may have the same title.
        of(MasterDataEntity::Project, title, None).await.unwrap();
    })
    .await;
}

#[tokio::test]
async fn a_created_project_in_use_stays() {
    with(async |app: App| {
        let p = seed_people(&app).await;
        let create = async |title: &str| {
            let input = ProjectInput { title: Some(title), ..ProjectInput::default() };
            write_master_data(&app, &p.org_id, &agent(&p.admin), async |w| {
                let id = master_data::create_project(w, &input).await?.id;
                Ok((w.operation_id.clone(), id))
            })
            .await
            .unwrap()
        };
        let revert = async |op: &str| {
            let mut tx = app.db.begin().await.unwrap();
            let done =
                revert_master_data_operation(&mut tx, op, &Writer::app(&p.admin.id), |_| Ok(())).await?;
            tx.commit().await.unwrap();
            Ok(done)
        };
        let (op, id) = create("Vom Agenten").await;
        let used = Booking { project_id: id.clone(), ..booking(&p, 1_700_000_000_000, 60) };
        let entry = entries::create(&app, &p.member, used).await.unwrap();
        assert_eq!(broken(revert(&op).await), AgentReason::Referenced);
        entries::delete(&app, &p.member, &entry).await.unwrap();
        assert_eq!(revert(&op).await.unwrap().removed, [(MasterDataEntity::Project, id)]);
        assert_eq!(broken(revert(&op).await), AgentReason::ChangedSince);

        // A person's later edit blocks it.
        let (op, id) = create("Noch eins").await;
        let edit = ProjectInput { description: Some("Von Hand"), ..ProjectInput::default() };
        write_master_data(&app, &p.org_id, &Writer::app(&p.admin.id), async |w| {
            master_data::update_project(w, &id, &edit).await
        })
        .await
        .unwrap();
        assert_eq!(broken(revert(&op).await), AgentReason::ChangedSince);
        let own: Vec<bool> = row_history(&app.db, &p.org_id, MasterDataEntity::Project, &id)
            .await
            .unwrap()
            .into_iter()
            .map(|h| h.revertible)
            .collect();
        assert_eq!(own, [false, false]);
    })
    .await;
}

#[tokio::test]
async fn master_data_is_changed_logged_and_taken_back() {
    with(async |app: App| {
        let p = seed_people(&app).await;
        let person = Writer::app(&p.admin.id);
        let known = load_master_data(&app, &p.org_id, None).await.unwrap();
        assert_eq!(known.projects.as_ref().unwrap()[0].customer_id.as_ref(), Some(&p.customer_id));
        let version = async || load_master_data(&app, &p.org_id, Some(&known.version)).await.unwrap();
        assert!(version().await.customers.is_none());

        // An agent's changes to all three, in one operation.
        let writer = agent(&p.admin);
        let op = write_master_data(&app, &p.org_id, &writer, async |w| {
            let customer = CustomerInput { city: Some("Bonn"), ..CustomerInput::default() };
            master_data::update_customer(w, &p.customer_id, &customer).await?;
            let project = ProjectInput { lead: Some(Some("u-member")), ..ProjectInput::default() };
            master_data::update_project(w, &p.project_id, &project).await?;
            let activity = ActivityInput { name: Some("Bau"), color: None };
            master_data::update_activity(w, &p.activity_id, &activity).await?;
            Ok(w.operation_id.clone())
        })
        .await
        .unwrap();
        let now = version().await;
        assert_ne!(now.version, known.version);
        assert_eq!(now.customers.unwrap()[0].city, "Bonn");
        let history = row_history(&app.db, &p.org_id, MasterDataEntity::Customer, "c-one").await.unwrap();
        assert!(history[0].revertible && history[0].actor_name.as_deref() == Some("Ada Admin"));

        let mut tx = app.db.begin().await.unwrap();
        let done = revert_master_data_operation(&mut tx, &op, &person, |_| Ok(())).await.unwrap();
        tx.commit().await.unwrap();
        assert_eq!((done.customers[0].city.as_str(), &done.projects[0].lead), ("Berlin", &None));
        assert_eq!((done.activities[0].name.as_str(), &done.activities[0].agent_via), ("Entwicklung", &None));

        // Customers and leads of other organisations do not exist here.
        for input in [
            ProjectInput { lead: Some(Some("u-other")), ..ProjectInput::default() },
            ProjectInput { customer_id: Some(Some("c-none")), ..ProjectInput::default() },
        ] {
            let done = write_master_data(&app, &p.org_id, &person, async |w| {
                master_data::update_project(w, &p.project_id, &input).await
            });
            assert_eq!(broken(done.await), AgentReason::NotFound);
        }
        let foreign = write_master_data(&app, &p.other_org_id, &person, async |w| {
            master_data::delete_customer(w, &p.customer_id).await
        });
        assert_eq!(broken(foreign.await), AgentReason::NotFound);

        // With bookings a project stays; its customer may go and is logged on both.
        entries::create(&app, &p.member, booking(&p, 1_700_000_000_000, 60)).await.unwrap();
        let deleted = write_master_data(&app, &p.org_id, &person, async |w| {
            let project = master_data::delete_project(w, &p.project_id).await?;
            master_data::delete_customer(w, &p.customer_id).await?;
            master_data::delete_activity(w, &p.activity_id).await?;
            Ok(project)
        });
        assert!(deleted.await.unwrap().is_none());
        let left = load_master_data(&app, &p.org_id, None).await.unwrap();
        assert_eq!(left.projects.unwrap()[0].customer_id, None);
        assert!(left.customers.unwrap().is_empty() && left.activities.unwrap().is_empty());
        let logged: Vec<(String, String)> =
            db::query_as("select entity, kind from master_data_changes order by seq desc limit 3")
                .fetch_all(&app.db)
                .await
                .unwrap();
        let row = |entity: &str, kind: &str| (entity.to_owned(), kind.to_owned());
        let expected = [row("activity", "deleted"), row("customer", "deleted"), row("project", "updated")];
        assert_eq!(logged, expected);

        let mut conn = app.db.acquire().await.unwrap();
        crate::default_activities::seed_default_activities(&mut conn, &p.other_org_id, None).await.unwrap();
        let theirs = load_master_data(&app, &p.other_org_id, None).await.unwrap();
        assert_eq!(theirs.activities.unwrap().len(), 5);
    })
    .await;
}

#[tokio::test]
async fn an_undo_that_is_not_allowed_leaves_everything() {
    with(async |app: App| {
        let p = seed_people(&app).await;
        let (op, entry) = agent_books(&app, &p, 1_700_000_000_000).await;
        let mut tx = app.db.begin().await.unwrap();
        let guard = |_: &EntryRow, before: Option<&crate::entry_store::EntrySnapshot>| {
            assert!(before.is_none());
            Err(crate::broken(AgentReason::Window, Text::same("Zu alt.")).into())
        };
        let done = revert_operation(&mut tx, &op, &agent(&p.member), |_, _| Ok(()), guard).await;
        assert_eq!(broken(done), AgentReason::Window);
        tx.commit().await.unwrap();
        assert_eq!(stored(&app).await, [entry]);
    })
    .await;
}

#[tokio::test]
async fn a_live_stream_starts_at_once_and_ends_with_its_session() {
    with(async |mut app: App| {
        let p = seed_people(&app).await;
        let me = &p.member;
        let (stop, shutdown) = watch::channel(false);
        app.shutdown = shutdown;
        let session = async |id: &str| {
            db::query("insert into sessions (id, user_id, expires_at, created_at) values ($1, $2, $3, $4)")
                .bind(id)
                .bind(&me.id)
                .bind(now_ms() + HOUR)
                .bind(now_ms())
                .execute(&app.db)
                .await
                .unwrap();
        };
        session("s-one").await;
        session("s-two").await;
        let mut one = Live::new(&app, me, "s-one");
        let mut two = Live::new(&app, me, "s-two");
        for live in [&mut one, &mut two] {
            let first = live.next().await.unwrap().unwrap();
            assert_eq!(first.r#type, pb::LiveEventType::LIVE_EVENT_TYPE_TIMER);
            assert!(!first.timer.is_set() && first.server_now.is_set());
        }

        // The listener may still be connecting: ask until the first event arrives.
        let started = async {
            loop {
                app.events.publish(&me.id, acta_platform::events::UserEvent::Entries).await;
                if let Ok(told) = timeout(Duration::from_millis(200), one.next()).await {
                    return told.unwrap().unwrap();
                }
            }
        };
        let told = timeout(Duration::from_secs(10), started).await.unwrap();
        assert_eq!(told.r#type, pb::LiveEventType::LIVE_EVENT_TYPE_ENTRIES);

        db::query("delete from sessions where id = 's-one'").execute(&app.db).await.unwrap();
        app.events.publish(&me.id, acta_platform::events::UserEvent::Session).await;
        timer::start(&app, me, task(&p.project_id), None).await.unwrap();
        // Entries that were asked for more than once may come before the end.
        let end = async |live: &mut Live| {
            while let Some(told) = live.next().await {
                match told {
                    Ok(told) if told.timer.is_set() => return Some(Kind::Invalid),
                    Ok(_) => {}
                    Err(e) => return e.kind(),
                }
            }
            None
        };
        let ends = timeout(Duration::from_secs(10), end(&mut one)).await.unwrap();
        assert_eq!(ends, Some(Kind::Unauthenticated));
        assert!(one.next().await.is_none());
        // The other session goes on and hears of the timer …
        let hears = timeout(Duration::from_secs(10), end(&mut two)).await.unwrap();
        assert_eq!(hears, Some(Kind::Invalid));
        // … until the server stops.
        stop.send(true).unwrap();
        assert!(timeout(Duration::from_secs(1), end(&mut two)).await.unwrap().is_none());
    })
    .await;
}
