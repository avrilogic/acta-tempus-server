//! Who is signed in, with what the frame of every page needs.

use acta_platform::db::{self, FromRow, Json};
use acta_platform::platform_settings::{UploadPolicy, upload_policy};
use acta_platform::{Actor, App, Result};

use crate::memberships::Membership;
use crate::onboarding::needs_onboarding;
use crate::org::{Organization, get_organization};

pub struct Me {
    pub user: Actor,
    /// The active one.
    pub organization: Option<Organization>,
    pub uploads: Option<UploadPolicy>,
    pub memberships: Vec<Membership>,
    pub unread_notifications: i32,
    pub needs_onboarding: bool,
    /// The nav count of the admin section (specs/014): only superadmins see it.
    pub open_agent_reports: i32,
    pub has_password: bool,
    /// Name and address of [`Actor::closed_org`].
    pub closed_org: Option<(String, String)>,
    /// "Fehler melden" in the user menu (specs/014 US5, FR-042).
    pub person_reports_enabled: bool,
}

/// Three queries side by side: every start of the app waits for them.
pub async fn load_me(app: &App, user: &Actor) -> Result<Me> {
    #[derive(FromRow)]
    struct Row {
        onboarding_completed_at: Option<i64>,
        unread: i32,
        open_reports: i32,
        person_reports: bool,
        has_password: bool,
        closed_name: Option<String>,
        closed_slug: Option<String>,
        memberships: Json<Vec<Membership>>,
    }
    let person = async {
        let row: Row = db::query_as(
            "select u.onboarding_completed_at,
               (select count(*)::int from notifications n where n.user_id = u.id and n.read_at is null
                  and ($3::text is null or n.org_id = $3)) as unread,
               case when $2 then (select count(*)::int from agent_reports where status = 'open') else 0 end
                 as open_reports,
               coalesce((select value = 'true' from platform_settings where key = 'personReportsEnabled'), false)
                 as person_reports,
               u.password_hash <> '' as has_password, c.name as closed_name, c.slug as closed_slug,
               (select coalesce(jsonb_agg(jsonb_build_object('org_id', o.id, 'name', o.name, 'slug', o.slug, 'kind', o.kind,
                         'primary_color', o.primary_color, 'role', m.role, 'joined_at', m.created_at)
                         order by o.name), '[]')
                from memberships m join organizations o on o.id = m.org_id where m.user_id = u.id
                  and ($3::text is null or m.org_id = $3)) as memberships
             from users u left join organizations c on c.id = $4 where u.id = $1",
        )
        .bind(&user.id)
        .bind(user.is_superadmin)
        .bind(&user.only_org)
        .bind(&user.closed_org)
        .fetch_one(&app.db)
        .await?;
        Ok(row)
    };
    let uploads = async {
        match &user.org_id {
            Some(org_id) => upload_policy(app, org_id).await.map(Some),
            None => Ok(None),
        }
    };
    let organization = async {
        match &user.org_id {
            Some(org_id) => get_organization(app, org_id).await,
            None => Ok(None),
        }
    };
    let (row, uploads, organization) = tokio::try_join!(person, uploads, organization)?;
    Ok(Me {
        organization,
        uploads,
        memberships: row.memberships.0,
        unread_notifications: row.unread,
        needs_onboarding: needs_onboarding(user, row.onboarding_completed_at),
        open_agent_reports: row.open_reports,
        person_reports_enabled: row.person_reports,
        has_password: row.has_password,
        closed_org: row.closed_name.zip(row.closed_slug),
        user: user.clone(),
    })
}
