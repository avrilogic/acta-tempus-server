//! The ways in, and the changes that must not lock anybody out or let anybody
//! into another organisation.
#![allow(clippy::unwrap_used, clippy::expect_used, reason = "test code: a panic is the failed test")]

use std::collections::BTreeSet;

use acta_accounts::auth::{self, create_session, hash_password};
use acta_accounts::fields::FormError;
use acta_accounts::invites::{self, Accepted, InviteStatus, JoinState, NewLink, NotAccepted};
use acta_accounts::memberships::{self, Change, org_people};
use acta_accounts::people::{self, AccountForm};
use acta_accounts::{account_lock, admin, delete_account, deletion, me, org, profile, rpc};
use acta_platform::access::Need;
use acta_platform::db::{self, Connection};
use acta_platform::session::{load_actor, session_id_of, validate_session};
use acta_platform::testdb::{self, People, seed_people};
use acta_platform::{Actor, App, Error, Kind, language, notifications, now_ms};
use acta_rules::i18n::{AppLocale, Text};
use acta_rules::permissions::{Ability, Role};
use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode, header};
use axum::middleware::from_fn;
use base64::Engine;
use connectrpc::ConnectRpcService;
use tower::ServiceExt;

const PASSWORD: &str = "geheim-12345";

/// What the person is told: kind and message.
fn refusal(e: impl Into<FormError>) -> (Kind, Text) {
    match e.into().error {
        Error::Refusal { kind, message } => (kind, message),
        fault => panic!("{fault:?}"),
    }
}

async fn run(app: &App, sql: &str) {
    app.db.script(&sql.replace("NOW", &now_ms().to_string())).await.unwrap();
}

async fn actor(app: &App, id: &str) -> Actor {
    load_actor(&app.db, id).await.unwrap().unwrap()
}

async fn sessions(app: &App, user_id: &str) -> i64 {
    db::query_scalar("select count(*) from sessions where user_id = $1")
        .bind(user_id)
        .fetch_one(&app.db)
        .await
        .unwrap()
}

/// Everybody can sign in with [`PASSWORD`].
async fn with_passwords(app: &App) -> People {
    let people = seed_people(app).await;
    let hash = hash_password(PASSWORD).await.unwrap();
    db::query("update users set password_hash = $1").bind(hash).execute(&app.db).await.unwrap();
    people
}

async fn book(app: &App) {
    book_for(app, "u-member", "p-one").await;
}

async fn book_for(app: &App, user_id: &str, project_id: &str) {
    db::query(
        "insert into time_entries (id, user_id, project_id, date, started_at, duration_sec)
         values ('e-one', $3, $4, $1, $2, 60)",
    )
    .bind(app.zone.midnight(now_ms()))
    .bind(now_ms())
    .bind(user_id)
    .bind(project_id)
    .execute(&app.db)
    .await
    .unwrap();
}

#[test]
fn every_call_has_its_line() {
    // No database: the calls are only counted.
    let app = tokio::runtime::Runtime::new().unwrap();
    app.block_on(testdb::with(async |app: App| {
        let router = rpc::register(&app, connectrpc::Router::new(), no_activities);
        let calls: BTreeSet<&str> = router.methods().collect();
        let lines: BTreeSet<&str> = rpc::ACCESS.iter().map(|(call, _)| *call).collect();
        assert_eq!(calls, lines);
        assert_eq!(lines.len(), rpc::ACCESS.len());

        let people = seed_people(&app).await;
        for (call, need) in rpc::ACCESS {
            if call.contains(".AdminService/") {
                assert_eq!(*need, Need::Can(Ability::AdminAccess), "{call}");
            }
            // A member manages neither people nor settings, an org admin no platform.
            if let Need::Can(ability) = *need {
                assert!(!people.member.can(ability) || ability == Ability::SettingsRead, "{call}");
                assert_eq!(people.admin.can(ability), ability != Ability::AdminAccess, "{call}");
            }
        }
    }));
}

#[tokio::test]
async fn signing_in() {
    testdb::with(async |app: App| {
        with_passwords(&app).await;
        let email = "member@one.test";
        let wrong = refusal(auth::sign_in(&app, email, "falsch").await.unwrap_err());
        let unknown = refusal(auth::sign_in(&app, "nobody@one.test", PASSWORD).await.unwrap_err());
        assert_eq!(wrong, (Kind::Invalid, Text::new("Ungültige Anmeldedaten.", "Invalid credentials.")));
        assert_eq!(unknown, wrong);

        let (user_id, session) = auth::sign_in(&app, email, PASSWORD).await.unwrap();
        assert_eq!(user_id, "u-member");
        let (user, _) = validate_session(&app.db, &session.token).await.unwrap().unwrap();
        assert_eq!(user.id, user_id);
        // The database never holds what the cookie does.
        let ids: Vec<String> = db::query_scalar("select id from sessions").fetch_all(&app.db).await.unwrap();
        assert_eq!(ids, [session_id_of(&session.token)]);

        // A success clears the counter; the fifth failure in a row blocks, also
        // for the right password, and only this address.
        for _ in 0..5 {
            auth::sign_in(&app, " member@one.test ", "falsch").await.unwrap_err();
        }
        let e = auth::sign_in(&app, email, PASSWORD).await.unwrap_err();
        assert_eq!(e.fields[0].0, "password");
        let (kind, message) = refusal(e);
        assert_eq!((kind, &*message.de), (Kind::TooMany, "Zu viele Fehlversuche. Bitte 15 Minuten warten."));
        auth::sign_in(&app, "admin@one.test", PASSWORD).await.unwrap();

        auth::delete_session(&app, &session.token).await.unwrap();
        assert!(validate_session(&app.db, &session.token).await.unwrap().is_none());
    })
    .await;
}

#[tokio::test]
async fn a_locked_account_is_out_until_unlocked() {
    testdb::with(async |app: App| {
        let people = with_passwords(&app).await;
        run(&app, "update users set is_superadmin = true where id = 'u-admin'").await;
        let boss = actor(&app, "u-admin").await;
        let open = create_session(&app, &people.member.id).await.unwrap().unwrap();

        admin::lock_user(&app, &boss, "u-member").await.unwrap();
        assert!(validate_session(&app.db, &open.token).await.unwrap().is_none());
        assert!(create_session(&app, "u-member").await.unwrap().is_none());
        // Said only to who knows the password.
        let (kind, message) = refusal(auth::sign_in(&app, "member@one.test", PASSWORD).await.unwrap_err());
        assert_eq!((kind, message), (Kind::Forbidden, account_lock::ACCOUNT_LOCKED));
        let (kind, _) = refusal(auth::sign_in(&app, "member@one.test", "falsch").await.unwrap_err());
        assert_eq!(kind, Kind::Invalid);

        admin::unlock_user(&app, "u-member").await.unwrap();
        auth::sign_in(&app, "member@one.test", PASSWORD).await.unwrap();

        // The platform keeps an admin who can sign in.
        run(&app, "update users set is_superadmin = true, disabled_at = NOW where id = 'u-other'").await;
        assert_eq!(
            account_lock::lock_account(&app, "u-admin").await.unwrap(),
            account_lock::Locked::LastAdmin
        );
        assert_eq!(refusal(admin::lock_user(&app, &boss, "u-admin").await.unwrap_err()).0, Kind::Invalid);
        assert_eq!(
            refusal(admin::set_superadmin(&app, "u-admin", false).await.unwrap_err()).0,
            Kind::Conflict
        );
        let other = actor(&app, "u-member").await;
        assert_eq!(refusal(admin::remove_user(&app, &other, "u-admin").await.unwrap_err()).0, Kind::Conflict);
    })
    .await;
}

#[tokio::test]
async fn sessions_of_the_old_backend_and_passwords() {
    testdb::with(async |app: App| {
        let people = with_passwords(&app).await;
        // Its format: 32 random bytes as hex in the cookie, their SHA-256 in the table.
        let token = "ab".repeat(32);
        db::query(
            "insert into sessions (id, user_id, expires_at, created_at) values ($1, 'u-member', $2, $3)",
        )
        .bind(session_id_of(&token))
        .bind(now_ms() + 20 * 86_400_000)
        .bind(now_ms())
        .execute(&app.db)
        .await
        .unwrap();
        assert!(validate_session(&app.db, &token).await.unwrap().is_some());

        // One's own password: this session goes on, the others end.
        create_session(&app, "u-member").await.unwrap().unwrap();
        let (_, mine) = validate_session(&app.db, &token).await.unwrap().unwrap();
        let change = async |current: &str, new: &str, confirm: &str| {
            profile::change_password(&app, &people.member, &mine, current, new, confirm).await
        };
        let e = change("falsch", "neu-12345", "neu-12345").await.unwrap_err();
        assert_eq!(
            e.fields[0],
            (
                "currentPassword",
                Text::new("Aktuelles Passwort ist falsch.", "The current password is wrong.")
            )
        );
        assert_eq!(change(PASSWORD, "neu-12345", "anders").await.unwrap_err().fields[0].0, "confirmPassword");
        change(PASSWORD, "neu-12345", "neu-12345").await.unwrap();
        assert_eq!(sessions(&app, "u-member").await, 1);
        assert!(validate_session(&app.db, &token).await.unwrap().is_some());

        // Set by an org admin: the person is out everywhere.
        let admin_session = "s-admin";
        people::reset_password(&app, &people.admin, admin_session, "u-member", PASSWORD).await.unwrap();
        assert_eq!(sessions(&app, "u-member").await, 0);
        auth::sign_in(&app, "member@one.test", PASSWORD).await.unwrap();
    })
    .await;
}

#[tokio::test]
async fn an_organisation_keeps_its_last_admin() {
    testdb::with(async |app: App| {
        let people = seed_people(&app).await;
        let last = (Kind::Conflict, memberships::LAST_ORGADMIN);
        let demote = people::set_role(&app, &people.admin, "u-admin", Some(Role::Member)).await;
        assert_eq!(refusal(demote.unwrap_err()), last);
        assert_eq!(refusal(people::leave_org(&app, &people.admin, "org-one").await.unwrap_err()), last);
        assert_eq!(refusal(admin::remove_org_member(&app, "org-one", "u-admin").await.unwrap_err()), last);

        people::set_role(&app, &people.admin, "u-member", Some(Role::Orgadmin)).await.unwrap();
        // Two admins leave at once: one stays.
        let (a, b) = tokio::join!(
            memberships::remove_membership(&app, "org-one", "u-admin"),
            memberships::remove_membership(&app, "org-one", "u-member")
        );
        let done = [a, b].into_iter().filter(|r| matches!(r, Ok(Change::Done))).count();
        assert_eq!(done, 1);
    })
    .await;
}

#[tokio::test]
async fn an_org_admin_reaches_only_the_own_organisation() {
    testdb::with(async |app: App| {
        let people = seed_people(&app).await;
        let me = &people.admin;
        // Somebody of another organisation.
        assert_eq!(
            refusal(people::set_role(&app, me, "u-other", None).await.unwrap_err()).0,
            Kind::Forbidden
        );
        assert_eq!(refusal(people::remove_member(&app, me, "u-other").await.unwrap_err()).0, Kind::Forbidden);
        let reset = people::reset_password(&app, me, "s", "u-other", "uebernommen-123").await;
        assert_eq!(refusal(reset.unwrap_err()).0, Kind::Forbidden);
        let invite = people::invite_member(&app, &people.other_admin, "x@y.test", None).await.unwrap();
        assert_eq!(refusal(people::revoke_invite(&app, me, &invite.id).await.unwrap_err()).0, Kind::NotFound);
        people::revoke_invite(&app, &people.other_admin, &invite.id).await.unwrap();

        // A member who also belongs elsewhere keeps the password; a platform
        // admin is changed only by another one.
        let member = AccountForm {
            email: " Neu@One.test ",
            username: "neu",
            first_name: "Nina",
            last_name: "Neu",
            password: PASSWORD,
            ..Default::default()
        };
        let id = people::create_member(&app, me, &member, Some(Role::Solo)).await.unwrap();
        let new = actor(&app, &id).await;
        assert_eq!(
            (new.email.as_str(), new.role, new.initials.as_str()),
            ("neu@one.test", Role::Member, "NN")
        );
        let again =
            people::create_member(&app, me, &AccountForm { email: "b@one.test", ..member }, None).await;
        assert_eq!(refusal(again.unwrap_err()).1.de, "E-Mail oder Benutzername bereits vergeben.");
        run(&app, &format!("insert into memberships values ('{id}', 'org-two', 'member', NOW)")).await;
        let reset = people::reset_password(&app, me, "s", &id, "uebernommen-123").await;
        assert!(refusal(reset.unwrap_err()).1.de.starts_with("Das Konto gehört auch zu anderen"));
        run(&app, "update users set is_superadmin = true where id = 'u-member'").await;
        let reset = people::reset_password(&app, me, "s", "u-member", "uebernommen-123").await;
        assert_eq!(refusal(reset.unwrap_err()).0, Kind::Forbidden);

        // The page: members with who belongs elsewhere too.
        let page = people::members_page(&app, "org-one").await.unwrap();
        let shared: Vec<_> = page.members.iter().map(|(p, shared)| (p.id.as_str(), *shared)).collect();
        assert_eq!(shared, [("u-admin", false), ("u-member", false), (id.as_str(), true)]);
    })
    .await;
}

#[tokio::test]
async fn bookings_outlive_the_membership_but_not_the_organisation() {
    testdb::with(async |app: App| {
        let people = seed_people(&app).await;
        book(&app).await;
        run(&app, "update users set is_superadmin = true where id = 'u-other'").await;
        let refused = admin::remove_user(&app, &people.other_admin, "u-member").await.unwrap_err();
        assert_eq!(refusal(refused), (Kind::Conflict, deletion::USER_HAS_BOOKINGS));

        people::remove_member(&app, &people.admin, "u-member").await.unwrap();
        assert_eq!(actor(&app, "u-member").await.org_id, None);
        let people_now = org_people(&app, "org-one").await.unwrap();
        let list: Vec<_> = people_now.iter().map(|p| (p.id.as_str(), p.is_member(), p.role())).collect();
        assert_eq!(list, [("u-admin", true, Role::Orgadmin), ("u-member", false, Role::Member)]);

        // Whoever belonged only here goes with the organisation; the former
        // member is no member and stays, as do platform admins and others.
        run(
            &app,
            "insert into memberships values ('u-other', 'org-one', 'member', NOW);
                   update organizations set logo_path = 'logos/org-one.png' where id = 'org-one'",
        )
        .await;
        app.storage.put("logos/org-one.png", vec![1].into(), "image/png").await.unwrap();
        deletion::delete_organization(&app, "org-one").await.unwrap();
        let left: Vec<String> =
            db::query_scalar("select id from users order by id").fetch_all(&app.db).await.unwrap();
        assert_eq!(left, ["u-member", "u-other"]);
        assert!(app.storage.get("logos/org-one.png").await.unwrap().is_none());
        assert!(deletion::delete_user(&app, "u-member").await.unwrap());
    })
    .await;
}

/// Deletes the account of `id` in a session of its own, as the page does it.
async fn goodbye(app: &App, id: &str, password: &str, seen: &[&str]) -> Result<(), (Kind, Text)> {
    let session = create_session(app, id).await.unwrap().unwrap();
    let (me, session) = validate_session(&app.db, &session.token).await.unwrap().unwrap();
    delete_account::delete_account(app, &me, &session, password, seen).await.map_err(refusal)
}

async fn count(app: &App, sql: &'static str) -> i64 {
    db::query_scalar(sql).fetch_one(&app.db).await.unwrap()
}

/// What `farewell` says about the organisations: deleted, kept, blocked.
async fn places(app: &App, id: &str) -> [Vec<String>; 3] {
    let farewell = delete_account::preview(app, &actor(app, id).await).await.unwrap();
    [farewell.deleted, farewell.kept, farewell.blocked].map(|l| l.into_iter().map(|p| p.id).collect())
}

#[tokio::test]
async fn whoever_is_alone_leaves_nothing_behind() {
    testdb::with(async |app: App| {
        with_passwords(&app).await;
        run(
            &app,
            "insert into organizations (id, name, slug, kind, created_at) values ('org-own', 'Olaf', 'olaf', 'personal', NOW);
             insert into memberships values ('u-other', 'org-own', 'solo', NOW);
             insert into customers (id, org_id, name, short_name, city, color, initials)
               values ('c-own', 'org-own', 'Olaf', 'Olaf', '', '#2B6CB0', 'O');
             insert into projects (id, org_id, title, customer_id, status, budget_hours)
               values ('p-own', 'org-own', 'Buch', 'c-own', 'active', 0);
             insert into documents (id, org_id, user_id, project_id, filename, mime_type, size, created_at)
               values ('d-one', 'org-own', 'u-other', 'p-own', 'a.txt', 'text/plain', 1, NOW)",
        )
        .await;
        book_for(&app, "u-other", "p-own").await;
        app.storage.put("documents/d-one", vec![1].into(), "text/plain").await.unwrap();
        assert_eq!(places(&app, "u-other").await, [vec!["org-own", "org-two"], vec![], vec![]]);

        let both = ["org-two", "org-own"];
        let wrong = goodbye(&app, "u-other", "falsch", &both).await.unwrap_err();
        assert_eq!(wrong.1.de, "Das Passwort stimmt nicht.");
        // The list on the page was an older one.
        let changed = goodbye(&app, "u-other", PASSWORD, &["org-own"]).await.unwrap_err();
        assert_eq!(changed.0, Kind::Conflict);
        assert_eq!(count(&app, "select count(*) from organizations").await, 3);

        goodbye(&app, "u-other", PASSWORD, &both).await.unwrap();
        assert_eq!(count(&app, "select count(*) from users where id = 'u-other'").await, 0);
        assert_eq!(count(&app, "select count(*) from organizations").await, 1);
        assert!(app.storage.get("documents/d-one").await.unwrap().is_none());
    })
    .await;
}

#[tokio::test]
async fn an_organisation_keeps_the_bookings_and_the_name() {
    testdb::with(async |app: App| {
        let people = with_passwords(&app).await;
        book(&app).await;
        run(
            &app,
            "insert into api_keys (id, user_id, org_id, name, lookup, secret_hash, scopes, expires_at, created_at)
               values ('k-one', 'u-member', 'org-one', 'Skript', 'p', 'h', '[]', NOW, NOW);
             insert into org_invites (id, org_id, token, email, role, created_at)
               values ('i-one', 'org-two', 't', 'member@one.test', 'member', NOW)",
        )
        .await;
        assert_eq!(places(&app, "u-member").await, [vec![], vec!["org-one"], vec![]]);
        goodbye(&app, "u-member", PASSWORD, &[]).await.unwrap();

        let list = org_people(&app, "org-one").await.unwrap();
        let mia = list.iter().find(|p| p.id == "u-member").unwrap();
        assert_eq!((mia.full_name().as_str(), mia.is_member()), ("Mia Member", false));
        assert!(!mia.email.contains("one.test") && mia.username != "member", "{mia:?}");
        for gone in [
            "select count(*) from sessions where user_id = 'u-member'",
            "select count(*) from memberships where user_id = 'u-member'",
            "select count(*) from api_keys where user_id = 'u-member'",
            "select count(*) from org_invites where email = 'member@one.test'",
        ] {
            assert_eq!(count(&app, gone).await, 0, "{gone}");
        }
        assert_eq!(notifications::unread_count(&app, &people.admin).await.unwrap(), 1);

        // Nobody opens it again, and the platform admin no longer sees it.
        assert!(auth::sign_in(&app, "member@one.test", PASSWORD).await.is_err());
        account_lock::unlock_account(&app, "u-member").await.unwrap();
        assert!(create_session(&app, "u-member").await.unwrap().is_none());
        assert!(admin::list_users(&app).await.unwrap().iter().all(|u| u.id != "u-member"));

        // The address is free, and the rest goes with the organisation.
        let again = AccountForm {
            email: "member@one.test",
            username: "member",
            first_name: "Mia",
            last_name: "Neu",
            password: PASSWORD,
            ..Default::default()
        };
        people::create_member(&app, &people.admin, &again, None).await.unwrap();
        deletion::delete_organization(&app, "org-one").await.unwrap();
        assert_eq!(count(&app, "select count(*) from users where id = 'u-member'").await, 0);
    })
    .await;
}

#[tokio::test]
async fn what_stands_in_the_way_of_leaving() {
    testdb::with(async |app: App| {
        with_passwords(&app).await;
        // The only org admin of others, though not of a team without anybody else.
        assert_eq!(places(&app, "u-admin").await, [vec![], vec![], vec!["org-one"]]);
        let refused = goodbye(&app, "u-admin", PASSWORD, &[]).await.unwrap_err();
        assert!(refused.1.de.contains("keinen Org-Admin"), "{refused:?}");

        run(&app, "update users set is_superadmin = true where id = 'u-other'").await;
        let refused = goodbye(&app, "u-other", PASSWORD, &["org-two"]).await.unwrap_err();
        assert!(refused.1.de.contains("letzte Superadmin"), "{refused:?}");

        db::query(
            "insert into attendance_records (id, user_id, org_id, date, clocked_in, created_at, updated_at)
             values ('at-one', 'u-member', 'org-one', $1, $2, $2, $2)",
        )
        .bind(app.zone.midnight(now_ms()))
        .bind(now_ms())
        .execute(&app.db)
        .await
        .unwrap();
        let refused = goodbye(&app, "u-member", PASSWORD, &[]).await.unwrap_err();
        assert!(refused.1.de.contains("eingestempelt"), "{refused:?}");
        // Whoever has only used the clock leaves their hours there, too.
        run(&app, "update attendance_records set clocked_out = NOW").await;
        goodbye(&app, "u-member", PASSWORD, &[]).await.unwrap();
        assert_eq!(count(&app, "select count(*) from attendance_records").await, 1);
    })
    .await;
}

#[tokio::test]
async fn invitations_and_links() {
    testdb::with(async |app: App| {
        let people = seed_people(&app).await;
        let (me, guest) = (&people.admin, &people.other_admin);
        let first = people::invite_member(&app, me, "Admin@Two.test", Some(Role::Orgadmin)).await.unwrap();
        let invite = people::invite_member(&app, me, "admin@two.test", None).await.unwrap();
        // The newest replaces the first; the account hears of each in the app.
        assert_eq!(
            invites::accept_invite(&app, &first.token, guest).await.unwrap(),
            Err(NotAccepted::Invite(InviteStatus::Revoked))
        );
        assert_eq!(notifications::unread_count(&app, &people.other_admin).await.unwrap(), 2);
        assert_eq!(invites::pending_invites_for(&app, "admin@two.test").await.unwrap().len(), 1);
        run(&app, "delete from memberships where user_id = 'u-member'").await;
        assert_eq!(
            invites::accept_invite(&app, &invite.token, &people.member).await.unwrap(),
            Err(NotAccepted::WrongEmail)
        );
        let found = invites::find_invite(&app, &invite.token).await.unwrap().unwrap();
        assert_eq!(found.inviter.as_deref(), Some("Ada Admin"));
        assert_eq!(
            invites::join_state(&app, &found, Some(&people.member)).await.unwrap(),
            JoinState::WrongEmail
        );

        let accepted = |joined| Ok(Accepted { org_id: "org-one".into(), joined });
        assert_eq!(invites::accept_invite(&app, &invite.token, guest).await.unwrap(), accepted(true));
        assert_eq!(invites::accept_invite(&app, &invite.token, guest).await.unwrap(), accepted(false));
        let now = actor(&app, "u-other").await;
        assert_eq!((now.org_id.as_deref(), now.role), (Some("org-one"), Role::Member));
        assert_eq!(invites::join_state(&app, &found, Some(guest)).await.unwrap(), JoinState::Member);
        // The inviter hears of it once, not a second time as an org admin.
        assert_eq!(notifications::unread_count(&app, &people.admin).await.unwrap(), 1);

        // A link for one: of two clicks at once only one gets in.
        let link = NewLink { role: Role::Member, label: "", expires_in_days: None, max_uses: Some(1) };
        let link = invites::create_join_link(&app, "org-two", &link, "u-other").await.unwrap();
        let (a, b) = tokio::join!(
            invites::accept_invite(&app, &link.token, me),
            invites::accept_invite(&app, &link.token, &people.member)
        );
        let (a, b) = (a.unwrap(), b.unwrap());
        assert!(a.is_ok() != b.is_ok(), "{a:?} {b:?}");
        assert_eq!(a.and(b).unwrap_err(), NotAccepted::Invite(InviteStatus::UsedUp));

        // Declining tells the inviter.
        run(&app, "delete from memberships where user_id = 'u-member'").await;
        let invite = people::invite_member(&app, me, "member@one.test", None).await.unwrap();
        assert!(!invites::decline_invite(&app, &invite.id, guest).await.unwrap());
        assert!(invites::decline_invite(&app, &invite.id, &people.member).await.unwrap());
        assert!(!invites::decline_invite(&app, &invite.id, &people.member).await.unwrap());
    })
    .await;
}

#[tokio::test]
async fn the_platform_area() {
    testdb::with(async |app: App| {
        let people = seed_people(&app).await;
        book(&app).await;
        run(
            &app,
            "insert into active_timers (user_id, org_id, project_id, state, started_at, updated_at)
                   select 'u-member', 'org-one', 'p-one', 'running', NOW, NOW",
        )
        .await;
        let totals = admin::totals(&app).await.unwrap();
        assert_eq!((totals.users, totals.entries, totals.open_reports), (3, 1, 0));
        let users = admin::list_users(&app).await.unwrap();
        let recording: Vec<_> = users.iter().map(|u| (u.id.as_str(), u.recording)).collect();
        assert_eq!(recording, [("u-admin", false), ("u-member", true), ("u-other", false)]);

        let form = AccountForm { email: "admin@two.test", ..Default::default() };
        assert!(admin::add_org_member(&app, "org-one", &form, None).await.unwrap());
        let again = admin::add_org_member(&app, "org-one", &form, None).await.unwrap_err();
        let (kind, message) = refusal(again);
        assert_eq!((kind, &*message.de), (Kind::Conflict, "Das Konto ist bereits Mitglied."));
        assert_eq!(admin::list_orgs(&app).await.unwrap()[0].member_count, 3);

        let me = &people.admin;
        let seed: admin::SeedActivities = |tx, org_id, _| {
            Box::pin(async move {
                let sql = "insert into activities (id, org_id, name) values ('a-new', $1, 'Meeting')";
                db::query(sql).bind(org_id).execute(tx).await?;
                Ok(())
            })
        };
        let id = admin::create_org(&app, me, "Dritte GmbH", "", seed).await.unwrap();
        let made = org::get_organization(&app, &id).await.unwrap().unwrap();
        assert_eq!((made.slug.as_str(), made.kind.as_str()), ("dritte-gmbh", "team"));
        let twice = admin::create_org(&app, me, "Dritte", "dritte-gmbh", seed).await.unwrap_err();
        assert_eq!(twice.fields, [("slug", org::SLUG_TAKEN)]);

        admin::set_org_uploads(&app, "org-one", Some(false)).await.unwrap();
        let page = admin::org_page(&app, "org-one").await.unwrap();
        assert!(!page.uploads.enabled() && page.members.len() == 3);
        let mut settings = admin::settings_page(&app).await.unwrap();
        assert_eq!((settings.storage_bytes, settings.overrides.len()), (0, 1));
        settings.settings.upload_max_mb = 101;
        settings.settings.org_quota_mb = -1;
        let e = admin::update_settings(&app, &settings.settings).await.unwrap_err();
        assert_eq!(e.fields.iter().map(|f| f.0).collect::<Vec<_>>(), ["uploadMaxMb", "orgQuotaMb"]);
    })
    .await;
}

#[tokio::test]
async fn me_profile_and_settings() {
    testdb::with(async |app: App| {
        let people = seed_people(&app).await;
        run(&app, "insert into platform_settings (key, value, updated_at) values ('personReportsEnabled', 'true', 0);
                   insert into notifications (id, user_id, type, data, created_at)
                   values ('n1', 'u-admin', 'member.joined', '{}', NOW)").await;
        let mine = me::load_me(&app, &people.admin).await.unwrap();
        let org = mine.organization.unwrap();
        assert_eq!((org.name.as_str(), org.weekly_hours_target), ("Erste GmbH", 40.0));
        assert_eq!((mine.memberships.len(), mine.unread_notifications), (1, 1));
        assert!(mine.person_reports_enabled && mine.needs_onboarding && mine.uploads.unwrap().enabled());
        assert!(!me::load_me(&app, &people.member).await.unwrap().needs_onboarding);
        run(&app, "update users set org_id = null where id = 'u-member'").await;
        let nobody = me::load_me(&app, &actor(&app, "u-member").await).await.unwrap();
        assert!(nobody.organization.is_none() && nobody.uploads.is_none());

        let mut input = profile::Profile {
            first_name: " Ädä ",
            last_name: "Admin",
            job_title: "",
            initials: "",
            color: "#123456",
            locale: Some(AppLocale::En),
        };
        profile::update_profile(&app, &people.admin, &input).await.unwrap();
        let now = actor(&app, "u-admin").await;
        assert_eq!((now.initials.as_str(), now.color.as_str()), ("ÄA", "#2B6CB0"));
        assert_eq!(now.locale.as_deref(), Some("en"));
        input.last_name = " ";
        let e = profile::update_profile(&app, &people.admin, &input).await.unwrap_err();
        assert_eq!(refusal(e).1.de, "Vor- und Nachname sind erforderlich.");

        let mut general = org::General {
            name: "Neu",
            slug: " Zweite ",
            default_locale: Some(AppLocale::De),
            screenshots_enabled: true,
        };
        let e = org::update_general(&app, "org-one", &general).await.unwrap_err();
        assert_eq!(e.fields, [("slug", org::SLUG_TAKEN)]);
        general.slug = "neu";
        org::update_general(&app, "org-one", &general).await.unwrap();
        assert!(org::update_branding(&app, "org-one", "#12345", "#123456").await.is_err());
        assert!(org::update_agent_access(&app, "org-one", true, 91).await.is_err());
        let changed = org::get_organization(&app, "org-one").await.unwrap().unwrap();
        assert_eq!((changed.slug.as_str(), changed.agent_access), ("neu", false));

        // What everybody sees at its address; a person's space shows nothing.
        let door = org::door(&app, "neu").await.unwrap().unwrap();
        assert_eq!((door.name.as_str(), door.has_logo), ("Neu", false));
        assert!(org::door(&app, "gibt-es-nicht").await.unwrap().is_none());
        run(&app, "update organizations set kind = 'personal' where id = 'org-one'").await;
        assert!(org::door(&app, "neu").await.unwrap().is_none());
    })
    .await;
}

#[tokio::test]
async fn the_sign_in_over_http() {
    testdb::with(async |app: App| {
        with_passwords(&app).await;
        let service = ConnectRpcService::new(rpc::register(&app, connectrpc::Router::new(), no_activities));
        let call = async |method: &str, cookie: &str, body: String| {
            let request = Request::post(format!("/acta.accounts.v1.SessionService/{method}"))
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, cookie)
                .body(Body::from(body))
                .unwrap();
            let response = service.clone().oneshot(request).await.unwrap();
            let (head, body) = response.into_parts();
            let body = to_bytes(Body::new(body), 1 << 20).await.unwrap();
            let cookies = head.headers.get_all(header::SET_COOKIE).iter().map(|c| c.to_str().unwrap());
            let cookie = cookies.map(str::to_owned).reduce(|all, one| format!("{all}\n{one}"));
            (head.status, cookie, serde_json::from_slice::<serde_json::Value>(&body).unwrap())
        };
        let form = |password: &str| format!(r#"{{"email":"admin@one.test","password":"{password}"}}"#);

        let (status, cookie, body) = call("SignIn", "", form("falsch")).await;
        assert_eq!((status, cookie), (StatusCode::BAD_REQUEST, None));
        assert_eq!(body["message"], "Ungültige Anmeldedaten.");
        // The field is in the error's details, as a protobuf message.
        assert_eq!(body["details"][0]["type"], "acta.accounts.v1.FieldError");
        let detail = body["details"][0]["value"].as_str().unwrap();
        let detail =
            base64::engine::general_purpose::STANDARD_NO_PAD.decode(detail.trim_end_matches('=')).unwrap();
        assert!(detail.windows(8).any(|w| w == b"password"));

        // The browser keeps the language of the account for the pages before the next sign-in.
        run(&app, "update users set locale = 'en' where id = 'u-admin'").await;
        let (status, cookie, body) = call("SignIn", "", form(PASSWORD)).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["me"]["currentUser"]["role"], "ROLE_ORGADMIN");
        assert_eq!(body["me"]["organization"]["workDays"], serde_json::json!([1, 2, 3, 4, 5]));
        let cookie = cookie.unwrap();
        let (cookie, language) = cookie.split_once('\n').unwrap();
        assert!(cookie.contains("HttpOnly; SameSite=Lax"), "{cookie}");
        assert!(language.starts_with("locale=en; Path=/; Max-Age=31536000;"), "{language}");

        let (status, ended, _) = call("SignOut", cookie.split(';').next().unwrap(), "{}".into()).await;
        assert_eq!(status, StatusCode::OK);
        assert!(ended.unwrap().contains("Max-Age=0"));
        assert_eq!(sessions(&app, "u-admin").await, 0);
    })
    .await;
}

#[tokio::test]
async fn a_refusal_in_the_language_of_who_asks() {
    testdb::with(async |app: App| {
        let people = seed_people(&app).await;
        let rpc = ConnectRpcService::new(rpc::register(&app, connectrpc::Router::new(), no_activities));
        let service = axum::Router::new().fallback_service(rpc).layer(from_fn(language::listen));
        let calls = std::cell::Cell::new(0);
        let told = async |actor: Option<Actor>, cookie: &str, accepts: &str| {
            // Another address each time: the fifth failure of one blocks it.
            calls.set(calls.get() + 1);
            let form = format!(r#"{{"email":"nobody{}@one.test","password":"falsch"}}"#, calls.get());
            let mut request = Request::post("/acta.accounts.v1.SessionService/SignIn")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, cookie)
                .header(header::ACCEPT_LANGUAGE, accepts)
                .body(Body::from(form))
                .unwrap();
            if let Some(actor) = actor {
                request.extensions_mut().insert(actor);
            }
            let body = to_bytes(service.clone().oneshot(request).await.unwrap().into_body(), 1 << 20).await;
            let body: serde_json::Value = serde_json::from_slice(&body.unwrap()).unwrap();
            body["message"].as_str().unwrap().to_owned()
        };
        let (de, en) = ("Ungültige Anmeldedaten.", "Invalid credentials.");
        assert_eq!(told(None, "", "").await, de);
        assert_eq!(told(None, "", "en-GB,de;q=0.5").await, en);
        assert_eq!(told(None, "locale=de", "en").await, de);
        // An account's own language counts before the browser's, the organisation's after it.
        let of = |own: Option<&str>, org: &str| {
            let (locale, org_locale) = (own.map(str::to_owned), Some(org.to_owned()));
            Some(Actor { locale, org_locale, ..people.member.clone() })
        };
        assert_eq!(told(of(Some("en"), "de"), "locale=de", "de").await, en);
        assert_eq!(told(of(None, "en"), "", "").await, en);
        assert_eq!(told(of(None, "en"), "", "de").await, de);
    })
    .await;
}

/// The activities of a new organisation come from an area above this one.
fn no_activities<'a>(
    _: &'a mut Connection,
    _: &'a str,
    _: Option<&'a str>,
) -> futures::future::BoxFuture<'a, acta_platform::Result<()>> {
    Box::pin(async { Ok(()) })
}
