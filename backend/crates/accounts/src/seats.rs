//! How many people an organisation may have (specs/023 US3). The program knows
//! the number and nothing of why it is that one: a platform admin sets it, for
//! all teams or for one.

use acta_platform::db::{self, Connection};
use acta_platform::platform_settings::get_platform_settings;
use acta_platform::{App, Error, Result, now_ms};
use acta_rules::i18n::Text;

use crate::invites::{Invite, InviteStatus};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seats {
    /// `None` = unlimited.
    pub limit: Option<i32>,
    /// Members and open e-mail invitations. More than the limit after it was
    /// lowered: nobody has to go.
    pub taken: i32,
}

impl Seats {
    /// Whether somebody may still come in.
    pub fn free(self) -> bool {
        self.limit.is_none_or(|limit| self.taken < limit)
    }
}

const TAKEN: &str = "select (select count(*) from memberships where org_id = $1)::int
        + (select count(*) from org_invites where org_id = $1 and email is not null and use_count = 0
           and revoked_at is null and declined_at is null and expires_at > $2)::int";

/// The number of the organisation, else that of the platform; 0 = unlimited.
fn limit(own: Option<i32>, platform: i32) -> Option<i32> {
    Some(own.unwrap_or(platform)).filter(|seats| *seats > 0)
}

pub async fn seats(app: &App, org_id: &str) -> Result<Seats> {
    let platform = get_platform_settings(app).await?.org_seats;
    let own: Option<i32> = db::query_scalar("select seats from organizations where id = $1")
        .bind(org_id)
        .fetch_one(&app.db)
        .await?;
    let taken = db::query_scalar(TAKEN).bind(org_id).bind(now_ms()).fetch_one(&app.db).await?;
    Ok(Seats { limit: limit(own, platform), taken })
}

/// Whether `invite` still has a seat. An open e-mail invitation takes one
/// itself, a join link does not.
pub async fn seat_for(app: &App, invite: &Invite) -> Result<bool> {
    let seats = seats(app, &invite.org_id).await?;
    let own = invite.email.is_some() && invite.status() == InviteStatus::Pending;
    Ok(Seats { taken: seats.taken - i32::from(own), ..seats }.free())
}

/// The link for an org admin: the address of the operator, or the way there that
/// takes a ticket along ([`crate::seats_page`]).
pub async fn seats_url(app: &App, org_id: &str) -> Result<Option<String>> {
    match app.config.seats_key {
        Some(_) => Ok(Some("/api/seats/open".to_owned())),
        None => seats_address(app, org_id).await,
    }
}

/// Where the seats are managed, if the operator has named an address.
pub(crate) async fn seats_address(app: &App, org_id: &str) -> Result<Option<String>> {
    let Some(url) = &app.config.seats_url else { return Ok(None) };
    let slug: String = db::query_scalar("select slug from organizations where id = $1")
        .bind(org_id)
        .fetch_one(&app.db)
        .await?;
    // Both are letters, digits and dashes: nothing to escape.
    Ok(Some(url.replace("{org}", org_id).replace("{slug}", &slug)))
}

/// The gate for whoever comes in, asked in the transaction that lets them in.
/// It keeps the organisation locked to the end, so that two do not share the
/// last seat; `platform` is [`PlatformSettings::org_seats`], read before.
///
/// Rows of `org_invites` are locked before the organisation, everywhere.
///
/// [`PlatformSettings::org_seats`]: acta_platform::platform_settings::PlatformSettings
pub(crate) async fn has_seat(tx: &mut Connection, org_id: &str, platform: i32) -> Result<bool> {
    let own: Option<i32> =
        db::query_scalar("select seats from organizations where id = $1 for no key update")
            .bind(org_id)
            .fetch_one(&mut *tx)
            .await?;
    // A statement of its own, after the lock: it sees who came in meanwhile.
    let taken = db::query_scalar(TAKEN).bind(org_id).bind(now_ms()).fetch_one(tx).await?;
    Ok(Seats { limit: limit(own, platform), taken }.free())
}

/// [`has_seat`] with the words for an org admin.
pub(crate) async fn claim_seat(tx: &mut Connection, org_id: &str, platform: i32) -> Result<()> {
    if has_seat(tx, org_id, platform).await? {
        return Ok(());
    }
    Err(Error::conflict(Text::new(
        "Alle Plätze sind belegt. Offene Einladungen zählen mit.",
        "All seats are taken. Open invitations count too.",
    )))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use acta_platform::platform_settings::{PlatformSettings, set_platform_settings};
    use acta_platform::testdb;
    use acta_rules::permissions::Role;

    use super::*;
    use crate::admin::set_org_seats;
    use crate::invites::{
        JoinState, NewLink, NotAccepted, accept_invite, create_join_link, find_invite, join_state,
    };
    use crate::people::{AccountForm, create_member, invite_member};

    #[tokio::test]
    async fn nobody_comes_in_without_a_seat() {
        testdb::with(async |app| {
            let p = testdb::seed_people(&app).await;
            let platform = async |org_seats| {
                let settings = PlatformSettings { org_seats, ..Default::default() };
                set_platform_settings(&app, &settings).await.unwrap();
            };
            assert_eq!(seats(&app, &p.org_id).await.unwrap(), Seats { limit: None, taken: 2 });
            platform(3).await;

            // The last seat goes to an invitation; the same one again takes no other.
            let invited = invite_member(&app, &p.admin, "admin@two.test", None).await.unwrap();
            let invited = invite_member(&app, &p.admin, &invited.email.unwrap(), None).await.unwrap();
            assert_eq!(seats(&app, &p.org_id).await.unwrap(), Seats { limit: Some(3), taken: 3 });
            assert!(seat_for(&app, &invited).await.unwrap());
            let full = invite_member(&app, &p.admin, "neu@one.test", None).await.unwrap_err();
            assert!(full.error.to_string().starts_with("Alle Plätze sind belegt."));
            let form = AccountForm {
                email: "neu@one.test",
                username: "neu",
                first_name: "Nele",
                last_name: "Neu",
                password: "password123",
                ..Default::default()
            };
            assert!(create_member(&app, &p.admin, &form, None).await.is_err());

            // A link takes none, so it leads nowhere now.
            let link = NewLink { role: Role::Member, label: "", expires_in_days: None, max_uses: None };
            let link = create_join_link(&app, &p.org_id, &link, &p.admin.id).await.unwrap();
            let found = find_invite(&app, &link.token).await.unwrap().unwrap();
            assert_eq!(join_state(&app, &found, None).await.unwrap(), JoinState::Full);
            let refused = accept_invite(&app, &link.token, &p.other_admin).await.unwrap();
            assert_eq!(refused, Err(NotAccepted::Full));
            // Who was invited still has their seat.
            assert!(accept_invite(&app, &invited.token, &p.other_admin).await.unwrap().is_ok());
            assert_eq!(seats(&app, &p.org_id).await.unwrap().taken, 3);

            // One more for this organisation alone.
            set_org_seats(&app, &p.org_id, Some(4)).await.unwrap();
            create_member(&app, &p.admin, &form, None).await.unwrap();
            assert!(!seats(&app, &p.org_id).await.unwrap().free());
            // Fewer than there are people: they stay, and so does the door for them.
            platform(1).await;
            set_org_seats(&app, &p.org_id, None).await.unwrap();
            assert_eq!(seats(&app, &p.org_id).await.unwrap(), Seats { limit: Some(1), taken: 4 });
            set_org_seats(&app, &p.org_id, Some(0)).await.unwrap();
            assert_eq!(seats(&app, &p.org_id).await.unwrap().limit, None);
            assert!(set_org_seats(&app, &p.org_id, Some(-1)).await.is_err());
        })
        .await;
    }

    #[tokio::test]
    async fn the_address_for_more_seats_names_the_organisation() {
        testdb::with(async |mut app| {
            let p = testdb::seed_people(&app).await;
            assert_eq!(seats_url(&app, &p.org_id).await.unwrap(), None);
            let config = Arc::make_mut(&mut app.config);
            config.seats_url = Some("https://shop.test/seats?org={org}&name={slug}".to_owned());
            let url = seats_url(&app, &p.org_id).await.unwrap().unwrap();
            assert_eq!(url, "https://shop.test/seats?org=org-one&name=erste");
        })
        .await;
    }
}
