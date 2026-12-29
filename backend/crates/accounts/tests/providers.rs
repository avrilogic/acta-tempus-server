//! Signing in with a provider: whom it lets in, and how far.
#![allow(clippy::unwrap_used, clippy::expect_used, reason = "test code: a panic is the failed test")]

use std::sync::Arc;

use acta_accounts::arrivals::{self, Landing, Wish};
use acta_accounts::auth::{self, create_session, hash_password};
use acta_accounts::providers::{self, NewSettings};
use acta_accounts::{address, me, memberships, people, profile};
use acta_platform::config::Oidc;
use acta_platform::db;
use acta_platform::session::{Session, validate_session};
use acta_platform::testdb::{self, People, seed_people};
use acta_platform::{Actor, App, Kind};
use acta_rules::permissions::Role;
use idp_kit::testing::{Switches, TestProvider};
use serde_json::{Value, json};

const PASSWORD: &str = "geheim-12345";

/// The installation with a key and an address, everybody with [`PASSWORD`].
async fn prepared(app: &mut App) -> People {
    let mut config = (*app.config).clone();
    config.origin = "https://zeit.test".into();
    config.secret_key = Some("k".repeat(32).into());
    app.config = Arc::new(config);
    let people = seed_people(app).await;
    let hash = hash_password(PASSWORD).await.unwrap();
    db::query("update users set password_hash = $1").bind(hash).execute(&app.db).await.unwrap();
    people
}

fn installation(app: &mut App, there: &TestProvider) {
    let settings = there.settings("");
    let mut config = (*app.config).clone();
    config.oidc = Some(Oidc {
        issuer: settings.issuer,
        client_id: settings.client_id,
        client_secret: settings.client_secret.reveal().into(),
        label: "Konto".into(),
    });
    app.config = Arc::new(config);
}

/// Who comes back from it from now on.
fn comes(there: &TestProvider, subject: &str, email: &str) {
    let claims = json!({ "sub": subject, "email": email, "name": "Ada Lovelace" });
    there.set(Switches { claims: claims.as_object().unwrap().clone(), ..Switches::default() });
}

type In = (Actor, Session);

async fn signed_in(app: &App, user_id: &str) -> In {
    let token = create_session(app, user_id).await.unwrap().unwrap().token;
    validate_session(&app.db, &token).await.unwrap().unwrap()
}

async fn trip(app: &App, there: &TestProvider, who: Option<&In>, slug: &str, wish: Wish) -> Landing {
    let who = who.map(|(me, session)| (me, session));
    let (address, token) = arrivals::begin(app, who, slug, wish, "/time").await.unwrap();
    let query = there.visit(&address).await;
    let at = (wish == Wish::Try || !slug.is_empty()).then_some("org-one");
    let landing = arrivals::arrive(app, who, &token, at, &query).await.unwrap();
    // The answer counts once.
    let again = arrivals::arrive(app, who, &token, at, &query).await.unwrap();
    assert_eq!(again.path, "/login?problem=expired");
    landing
}

async fn opened(app: &App, landing: Landing) -> In {
    validate_session(&app.db, &landing.session.unwrap().token).await.unwrap().unwrap()
}

/// Org one gets `there` as its provider, tried and switched on by its admin.
async fn set_up(app: &App, there: &TestProvider, required: bool) -> In {
    let admin = signed_in(app, "u-admin").await;
    let (me, session) = (&admin.0, &admin.1);
    let settings = there.settings("");
    let new = NewSettings {
        label: "Entra",
        issuer: &settings.issuer,
        client_id: &settings.client_id,
        client_secret: settings.client_secret.reveal(),
    };
    providers::save(app, me, session, new, PASSWORD).await.unwrap();
    let early = providers::set_use(app, me, session, true, false, PASSWORD).await.unwrap_err();
    assert_eq!(early.error.kind(), Some(Kind::Conflict));
    comes(there, "s-admin", "admin@one.test");
    let tried = trip(app, there, Some(&admin), "", Wish::Try).await;
    assert_eq!(tried.path, "/settings/sign-in?tried=1");
    providers::set_use(app, me, session, true, required, PASSWORD).await.unwrap();
    admin
}

#[tokio::test]
async fn the_provider_of_the_installation_opens_the_whole_account() {
    testdb::with(async |mut app: App| {
        prepared(&mut app).await;
        let there = TestProvider::start().await;
        installation(&mut app, &there);
        // The address of somebody: they are asked, not let in.
        comes(&there, "s-1", "member@one.test");
        let landing = trip(&app, &there, None, "", Wish::SignIn).await;
        assert!(landing.session.is_none() && landing.path == "/connect");
        let token = landing.arrival.unwrap();
        let waiting = arrivals::waiting(&app, &token).await.unwrap().unwrap();
        assert_eq!((waiting.label.as_str(), waiting.names()), ("Konto", ("Ada", "Lovelace")));
        assert!(waiting.vouches_for("member@one.test") && !waiting.vouches_for("admin@one.test"));
        let wrong = arrivals::connect(&app, None, &token, "member@one.test", "falsch").await;
        assert!(wrong.is_err());
        let landing = arrivals::connect(&app, None, &token, "member@one.test", PASSWORD).await.unwrap();
        assert_eq!(landing.path, "/time");
        assert_eq!(opened(&app, landing).await.0.id, "u-member");
        assert!(arrivals::connect(&app, None, &token, "admin@one.test", PASSWORD).await.is_err());
        // It has the same address, so that is known to be theirs.
        assert!(address::is_confirmed(&app, "u-member").await.unwrap());
        assert!(!address::is_confirmed(&app, "u-admin").await.unwrap());

        // From now on it opens the account, all of it, and ends the session of before.
        let before = signed_in(&app, "u-other").await;
        let landing = trip(&app, &there, Some(&before), "", Wish::SignIn).await;
        assert_eq!(landing.path, "/time");
        let (me, session) = opened(&app, landing).await;
        assert_eq!((me.id.as_str(), me.only_org.as_deref()), ("u-member", None));
        let left: i64 = db::query_scalar("select count(*) from sessions where user_id = 'u-other'")
            .fetch_one(&app.db)
            .await
            .unwrap();
        assert_eq!(left, 0);

        // Nobody else sets a password that its owner would not miss.
        let admin = signed_in(&app, "u-admin").await;
        let reset = people::reset_password(&app, &admin.0, &admin.1.id, "u-member", "uebernommen-1").await;
        assert_eq!(reset.unwrap_err().error.kind(), Some(Kind::Forbidden));

        // Connecting never changes who is signed in.
        let other = signed_in(&app, "u-other").await;
        let landing = trip(&app, &there, Some(&other), "", Wish::Connect).await;
        assert!(landing.session.is_none() && landing.path == "/profile?problem=other-account");

        // Without a password the only way in stays.
        db::query("update users set password_hash = '' where id = 'u-member'")
            .execute(&app.db)
            .await
            .unwrap();
        let ways = providers::ways(&app, &me.id).await.unwrap();
        assert_eq!(ways[0].label.as_deref(), Some("Konto"));
        let last = providers::disconnect(&app, &me, &session, &ways[0].id, "").await.unwrap_err();
        assert_eq!(last.error.kind(), Some(Kind::Conflict));
        // Fresh from the provider, a first password needs no old one; later it does.
        let late = Session { created_at: 0, ..session.clone() };
        assert!(profile::change_password(&app, &me, &late, "", PASSWORD, PASSWORD).await.is_err());
        profile::change_password(&app, &me, &session, "", PASSWORD, PASSWORD).await.unwrap();
        providers::disconnect(&app, &me, &session, &ways[0].id, PASSWORD).await.unwrap();
        // In case it was somebody else.
        let mut told: Vec<(String, Value)> =
            db::query_as("select type, data from notifications where user_id = $1")
                .bind(&me.id)
                .fetch_all(&app.db)
                .await
                .unwrap();
        told.sort_by(|a, b| a.0.cmp(&b.0));
        let provider = json!({ "provider": "Konto" });
        assert_eq!(
            told,
            [
                ("account.connected".into(), provider.clone()),
                ("account.disconnected".into(), provider),
                ("account.password".into(), json!({}))
            ]
        );

        // Turned back there.
        comes(&there, "s-1", "member@one.test");
        let (_, token) = arrivals::begin(&app, None, "", Wish::SignIn, "//evil.test").await.unwrap();
        let back = arrivals::arrive(&app, None, &token, None, "error=access_denied").await.unwrap();
        assert!(back.path.starts_with("/login?problem="), "{}", back.path);
    })
    .await;
}

#[tokio::test]
async fn the_provider_of_an_organisation_opens_that_one() {
    testdb::with(async |mut app: App| {
        prepared(&mut app).await;
        let there = TestProvider::start().await;
        set_up(&app, &there, false).await;
        // Mia is in both organisations; the second is active.
        app.db
            .script("insert into memberships (user_id, org_id, role, created_at) values ('u-member', 'org-two', 'member', 1);
                     update users set org_id = 'org-two', is_superadmin = true where id = 'u-member';")
            .await
            .unwrap();
        comes(&there, "s-2", "member@one.test");
        let landing = trip(&app, &there, None, "erste", Wish::SignIn).await;
        let token = landing.arrival.unwrap();
        assert!(!arrivals::waiting(&app, &token).await.unwrap().unwrap().vouches_for("member@one.test"));
        let landing = arrivals::connect(&app, None, &token, "member@one.test", PASSWORD).await.unwrap();
        assert_eq!(landing.path, "/enter/erste?to=%2Ftime");
        assert!(opened(&app, landing).await.0.whole().is_ok());

        // By itself it opens org one, no platform, and nothing that is the account's.
        let (me, session) = opened(&app, trip(&app, &there, None, "erste", Wish::SignIn).await).await;
        assert_eq!((me.org().unwrap(), me.only_org.as_deref()), ("org-one", Some("org-one")));
        assert!(!me.is_superadmin && me.whole().is_err());
        let seen = me::load_me(&app, &me).await.unwrap();
        assert_eq!(seen.memberships.iter().map(|m| m.org_id.as_str()).collect::<Vec<_>>(), ["org-one"]);
        assert_eq!(memberships::list_memberships(&app, &me).await.unwrap().len(), 1);
        assert!(providers::disconnect(&app, &me, &session, "x", PASSWORD).await.is_err());
        // Nor what others see of it, until it belongs to this organisation alone.
        let new = profile::Profile {
            first_name: "Mia",
            last_name: "Neu",
            job_title: "",
            initials: "",
            color: "",
            locale: None,
        };
        let change = async || profile::update_profile(&app, &me, &new).await;
        assert_eq!(change().await.unwrap_err().kind(), Some(Kind::Forbidden));

        // Of the same person's whole session it opens the door of org one only.
        let whole = signed_in(&app, "u-member").await;
        let landing = trip(&app, &there, Some(&whole), "erste", Wish::SignIn).await;
        assert!(landing.session.is_none() && landing.path == "/enter/erste?to=%2Ftime");

        // Whoever is removed is out, and the provider alone does not bring them back.
        let landing = trip(&app, &there, None, "erste", Wish::SignIn).await;
        let token = landing.session.unwrap().token;
        let admin = signed_in(&app, "u-admin").await.0;
        app.db.script("update users set is_superadmin = false where id = 'u-member'").await.unwrap();
        people::remove_member(&app, &admin, "u-member").await.unwrap();
        assert!(validate_session(&app.db, &token).await.unwrap().is_none());
        let landing = trip(&app, &there, None, "erste", Wish::SignIn).await;
        assert!(landing.session.is_none() && landing.path == "/enter/erste?problem=not-member");
        // Not even as somebody whom the provider brings for the first time.
        comes(&there, "s-3", "member@one.test");
        let arrival = trip(&app, &there, None, "erste", Wish::SignIn).await.arrival.unwrap();
        let back = arrivals::connect(&app, None, &arrival, "member@one.test", PASSWORD).await.unwrap_err();
        assert!(back.error.to_string().starts_with("Du warst hier schon"), "{}", back.error);
        // An invitation does, and they accept it themselves.
        let invite = people::invite_member(&app, &admin, "member@one.test", None).await.unwrap();
        comes(&there, "s-2", "member@one.test");
        let landing = trip(&app, &there, None, "erste", Wish::SignIn).await;
        assert!(landing.session.is_none() && landing.path == format!("/join/{}", invite.token));
        let gone = memberships::get_membership(&app, "u-member", "org-one").await.unwrap();
        assert!(gone.is_none());
    })
    .await;
}

#[tokio::test]
async fn a_provider_gets_neither_more_people_nor_more_rights() {
    testdb::with(async |mut app: App| {
        prepared(&mut app).await;
        let there = TestProvider::start().await;
        let admin = set_up(&app, &there, false).await;
        installation(&mut app, &there);

        // Sent on to another provider: its code is not told to the first one.
        let (address, token) = arrivals::begin(&app, None, "erste", Wish::SignIn, "/").await.unwrap();
        let query = there.visit(&address).await;
        for at in [None, Some("org-two")] {
            let (_, token) = arrivals::begin(&app, None, "erste", Wish::SignIn, "/").await.unwrap();
            let back = arrivals::arrive(&app, None, &token, at, &query).await.unwrap();
            assert!(back.session.is_none() && back.path == "/enter/erste?problem=invalid", "{}", back.path);
        }
        let asked = there.asked("/token");
        assert!(arrivals::arrive(&app, None, &token, None, &query).await.unwrap().session.is_none());
        assert_eq!(there.asked("/token"), asked);

        // As an org admin through the provider: nothing that opens a whole account.
        comes(&there, "s-admin", "admin@one.test");
        let (me, session) = opened(&app, trip(&app, &there, None, "erste", Wish::SignIn).await).await;
        assert!(me.whole().is_err());
        for user_id in ["u-admin", "u-member"] {
            let reset = people::reset_password(&app, &me, &session.id, user_id, "uebernommen-1").await;
            assert_eq!(reset.unwrap_err().error.kind(), Some(Kind::Forbidden));
        }
        let role = Some(Role::Orgadmin);
        assert!(people::set_role(&app, &me, "u-member", role).await.is_err());
        assert!(people::invite_member(&app, &me, "neu@one.test", role).await.is_err());
        assert!(people::create_link(&app, &me, role, "", 0, 0).await.is_err());
        people::invite_member(&app, &me, "neu@one.test", None).await.unwrap();

        // Switched off: its sessions end, and who was on the way does not arrive.
        comes(&there, "s-9", "member@one.test");
        let arrival = trip(&app, &there, None, "erste", Wish::SignIn).await.arrival.unwrap();
        let count = async || -> i64 {
            let sql = "select (select count(*) from sessions where scope_org_id = 'org-one')
                       + (select count(*) from session_proofs where org_id = 'org-one')";
            db::query_scalar(sql).fetch_one(&app.db).await.unwrap()
        };
        assert_eq!(count().await, 2);
        providers::set_use(&app, &admin.0, &admin.1, false, false, PASSWORD).await.unwrap();
        assert_eq!(count().await, 0);
        let late = arrivals::connect(&app, None, &arrival, "member@one.test", PASSWORD).await;
        assert_eq!(late.unwrap_err().error.kind(), Some(Kind::Conflict));
    })
    .await;
}

#[tokio::test]
async fn an_organisation_that_opens_only_through_its_provider() {
    testdb::with(async |mut app: App| {
        prepared(&mut app).await;
        let there = TestProvider::start().await;
        let admin = set_up(&app, &there, true).await;
        comes(&there, "s-2", "member@one.test");
        // The password still opens the account, and not this organisation.
        let (user_id, session) = auth::sign_in(&app, "member@one.test", PASSWORD).await.unwrap();
        let member = validate_session(&app.db, &session.token).await.unwrap().unwrap();
        assert_eq!((member.0.org_id.as_deref(), member.0.closed_org.as_deref()), (None, Some("org-one")));
        let closed = me::load_me(&app, &member.0).await.unwrap().closed_org.unwrap();
        assert_eq!(closed, ("Erste GmbH".to_owned(), "erste".to_owned()));
        let landing = trip(&app, &there, Some(&member), "erste", Wish::SignIn).await;
        let who = Some((&member.0, &member.1));
        let landing = arrivals::connect(&app, who, &landing.arrival.unwrap(), "", PASSWORD).await.unwrap();
        assert!(landing.session.is_none());
        let member = validate_session(&app.db, &session.token).await.unwrap().unwrap().0;
        assert_eq!((member.id, member.org_id.as_deref()), (user_id, Some("org-one")));

        // Nobody requires it from a session that has not been there.
        let (me, session) = signed_in(&app, "u-admin").await;
        assert!(me.org().is_err());
        assert!(providers::set_use(&app, &me, &session, true, true, PASSWORD).await.is_err());

        // Another client: off until somebody has tried it, with its own secret.
        let settings = there.settings("");
        let mut new =
            NewSettings { label: "Entra", issuer: &settings.issuer, client_id: "x", client_secret: "" };
        let (me, session) = (&admin.0, &admin.1);
        let missing = providers::save(&app, me, session, new, PASSWORD).await.unwrap_err();
        assert_eq!(missing.fields[0].0, "clientSecret");
        new.client_secret = "neu";
        providers::save(&app, me, session, new, PASSWORD).await.unwrap();
        let now = providers::org_provider(&app, "org-one").await.unwrap().unwrap();
        assert!(!now.enabled && !now.required && now.tested_at.is_none());
        assert!(arrivals::begin(&app, None, "erste", Wish::SignIn, "/").await.is_err());
        for issuer in ["http://login.example.com", "https://10.0.0.1"] {
            let inside = NewSettings { issuer, ..new };
            let refused = providers::save(&app, me, session, inside, PASSWORD).await.unwrap_err();
            assert_eq!(refused.fields[0].0, "issuer", "{issuer}");
        }
    })
    .await;
}
