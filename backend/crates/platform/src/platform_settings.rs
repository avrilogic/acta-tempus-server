//! Platform-wide settings, changed by platform admins on /admin/settings
//! (docu/feat/collaboration P1–P5).
//! Key/value rows; a missing or unusable value is the default, which keeps the
//! behaviour from before the setting existed.
//!
//! Read from the table each time, without the ten-second cache of the old
//! backend: a few rows cost less than the round trip, and a switch turned off
//! counts on every replica from the next call on.

use acta_rules::i18n::Text;
use acta_rules::text;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{App, Error, Result, db, now_ms};

/// The proxy and the server take request bodies up to 110 MB (plan E11).
pub const UPLOAD_MAX_MB_LIMIT: i32 = 100;
const MB: i64 = 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Registration {
    Open,
    /// `/register` only works with an invitation token.
    Invite,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlatformSettings {
    pub registration: Registration,
    pub uploads_enabled: bool,
    /// Per file.
    pub upload_max_mb: i32,
    /// Documents and screenshots per organisation; 0 = unlimited.
    pub org_quota_mb: i32,
    /// People per team organisation unless it has a number of its own; 0 =
    /// unlimited (specs/023).
    pub org_seats: i32,
    /// The MCP service at /mcp (specs/013 FR-011); off until a superadmin turns it on.
    pub mcp_enabled: bool,
    /// `report_issue` on /mcp (specs/014 FR-010); off until a superadmin turns it on.
    pub agent_reports_enabled: bool,
    /// "Fehler melden" in the user menu (specs/014 US5, FR-041); off until a superadmin turns it on.
    pub person_reports_enabled: bool,
}

impl Default for PlatformSettings {
    fn default() -> Self {
        Self {
            registration: Registration::Open,
            uploads_enabled: true,
            upload_max_mb: 10,
            org_quota_mb: 1024,
            org_seats: 0,
            mcp_enabled: false,
            agent_reports_enabled: false,
            person_reports_enabled: false,
        }
    }
}

/// What is no setting or out of range falls back to the default.
fn sanitize(raw: &Value) -> PlatformSettings {
    let default = PlatformSettings::default();
    let flag = |key: &str, fallback| raw[key].as_bool().unwrap_or(fallback);
    // A fraction set by hand rounds up, as 0 would mean something else.
    let whole = |key: &str| raw[key].as_f64().map(|n| n.ceil() as i32);
    PlatformSettings {
        registration: Registration::deserialize(&raw["registration"]).unwrap_or(default.registration),
        uploads_enabled: flag("uploadsEnabled", default.uploads_enabled),
        upload_max_mb: whole("uploadMaxMb")
            .filter(|mb| *mb > 0)
            .map_or(default.upload_max_mb, |mb| mb.min(UPLOAD_MAX_MB_LIMIT)),
        org_quota_mb: whole("orgQuotaMb").filter(|mb| *mb >= 0).unwrap_or(default.org_quota_mb),
        org_seats: whole("orgSeats").filter(|seats| *seats >= 0).unwrap_or(default.org_seats),
        mcp_enabled: flag("mcpEnabled", default.mcp_enabled),
        agent_reports_enabled: flag("agentReportsEnabled", default.agent_reports_enabled),
        person_reports_enabled: flag("personReportsEnabled", default.person_reports_enabled),
    }
}

pub async fn get_platform_settings(app: &App) -> Result<PlatformSettings> {
    let rows: Vec<(String, Value)> =
        db::query_as("select key, value from platform_settings").fetch_all(&app.db).await?;
    Ok(sanitize(&Value::Object(rows.into_iter().collect())))
}

/// Stores every setting; to change one, change it in what
/// [`get_platform_settings`] returned.
pub async fn set_platform_settings(app: &App, settings: &PlatformSettings) -> Result<()> {
    let Value::Object(next) = serde_json::to_value(sanitize(&serde_json::to_value(settings)?))? else {
        return Err(Error::fault("the settings are no object"));
    };
    let (keys, values): (Vec<String>, Vec<String>) =
        next.into_iter().map(|(key, value)| (key, value.to_string())).unzip();
    db::query(
        "insert into platform_settings (key, value, updated_at)
         select s.key, s.value::jsonb, $3 from unnest($1::text[], $2::text[]) s (key, value) where true
         on conflict (key) do update set value = excluded.value, updated_at = excluded.updated_at",
    )
    .bind(keys)
    .bind(values)
    .bind(now_ms())
    .execute(&app.db)
    .await?;
    Ok(())
}

/// Who switched uploads off.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum BlockedBy {
    Platform,
    Organization,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UploadPolicy {
    /// `None` = uploads are on.
    pub blocked_by: Option<BlockedBy>,
    pub max_file_bytes: i64,
    /// 0 = unlimited.
    pub quota_bytes: i64,
    pub used_bytes: i64,
}

impl UploadPolicy {
    pub fn enabled(&self) -> bool {
        self.blocked_by.is_none()
    }
}

/// Why an upload of `size` bytes is refused, or `None`.
pub fn upload_refusal(policy: &UploadPolicy, size: i64) -> Option<Text> {
    match policy.blocked_by {
        Some(BlockedBy::Organization) => {
            return Some(Text::new(
                "Datei-Uploads sind für diese Organisation deaktiviert.",
                "File uploads are turned off for this organisation.",
            ));
        }
        Some(BlockedBy::Platform) => {
            return Some(Text::new(
                "Datei-Uploads sind auf dieser Plattform deaktiviert.",
                "File uploads are turned off on this platform.",
            ));
        }
        None => {}
    }
    if size > policy.max_file_bytes {
        return Some(text!(
            "Datei zu groß (max. {} MB).",
            "File too large (max. {} MB).",
            policy.max_file_bytes / MB
        ));
    }
    if policy.quota_bytes > 0 && policy.used_bytes + size > policy.quota_bytes {
        return Some(text!(
            "Speicherplatz der Organisation erschöpft ({} MB).",
            "The storage of the organisation is used up ({} MB).",
            policy.quota_bytes / MB
        ));
    }
    None
}

/// Effective upload rules for an organisation: platform switch, override,
/// limits (P2, P3) and the bytes of its documents and screenshots.
pub async fn upload_policy(app: &App, org_id: &str) -> Result<UploadPolicy> {
    let settings = get_platform_settings(app).await?;
    let (allowed, used_bytes): (Option<bool>, i64) = db::query_as(
        "select (select uploads_enabled from organizations where id = $1),
           (select coalesce(sum(size), 0) from documents where org_id = $1)
             + (select coalesce(sum(size), 0) from screenshots where org_id = $1)",
    )
    .bind(org_id)
    .fetch_one(&app.db)
    .await?;
    let enabled = allowed.unwrap_or(settings.uploads_enabled);
    Ok(UploadPolicy {
        blocked_by: match allowed {
            _ if enabled => None,
            Some(_) => Some(BlockedBy::Organization),
            None => Some(BlockedBy::Platform),
        },
        max_file_bytes: i64::from(settings.upload_max_mb) * MB,
        quota_bytes: i64::from(settings.org_quota_mb) * MB,
        used_bytes,
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::testdb;

    #[test]
    fn unusable_values_are_the_default() {
        let default = PlatformSettings::default();
        let bad = json!({
            "registration": "closed", "uploadsEnabled": "yes", "uploadMaxMb": 0, "orgQuotaMb": -1, "orgSeats": -5,
            "mcpEnabled": 1
        });
        assert_eq!(sanitize(&bad), default);
        assert_eq!(sanitize(&json!({})), default);
        let some =
            sanitize(&json!({ "registration": "invite", "uploadMaxMb": 500, "orgQuotaMb": 0, "other": 1 }));
        let registration = Registration::Invite;
        assert_eq!(some, PlatformSettings { registration, upload_max_mb: 100, org_quota_mb: 0, ..default });
    }

    #[test]
    fn why_an_upload_is_refused() {
        let policy = UploadPolicy {
            blocked_by: None,
            max_file_bytes: 10 * MB,
            quota_bytes: 12 * MB,
            used_bytes: 5 * MB,
        };
        let refusal =
            |policy, size| upload_refusal(&policy, size).map_or(String::new(), |text| text.de.into_owned());
        assert_eq!(refusal(policy, 7 * MB), "");
        assert_eq!(refusal(policy, 7 * MB + 1), "Speicherplatz der Organisation erschöpft (12 MB).");
        assert_eq!(refusal(policy, 10 * MB + 1), "Datei zu groß (max. 10 MB).");
        assert_eq!(refusal(UploadPolicy { quota_bytes: 0, ..policy }, 10 * MB), "");
        let off = UploadPolicy { blocked_by: Some(BlockedBy::Platform), ..policy };
        assert_eq!(refusal(off, 1), "Datei-Uploads sind auf dieser Plattform deaktiviert.");
    }

    #[tokio::test]
    async fn settings_and_the_policy_of_an_organisation() {
        testdb::with(async |app: App| {
            let org = testdb::seed_people(&app).await.org_id;
            let sql = async |sql: &'static str| {
                app.db.script(sql).await.unwrap();
            };
            assert_eq!(get_platform_settings(&app).await.unwrap(), PlatformSettings::default());
            // A key of somebody else in the same table stays as it is.
            sql("insert into platform_settings values ('agentReports.postgateCursor', '\"c1\"', 1);
                 insert into documents (id, project_id, org_id, user_id, filename, mime_type, size, created_at)
                   values ('d', 'p-one', 'org-one', 'u-admin', 'a', 'text/plain', 700, 1);
                 insert into screenshots (id, org_id, user_id, captured_at, width, height, size)
                   values ('s', 'org-one', 'u-admin', 1, 1, 1, 50);")
            .await;
            let policy = upload_policy(&app, &org).await.unwrap();
            assert_eq!((policy.blocked_by, policy.used_bytes), (None, 750));
            assert_eq!((policy.max_file_bytes, policy.quota_bytes), (10 * MB, 1024 * MB));

            let off = PlatformSettings { uploads_enabled: false, mcp_enabled: true, ..Default::default() };
            for _ in 0..2 {
                set_platform_settings(&app, &off).await.unwrap();
                assert_eq!(get_platform_settings(&app).await.unwrap(), off);
            }
            let (rows,): (i64,) = db::query_as("select count(*) from platform_settings where value <> '\"c1\"'")
                .fetch_one(&app.db)
                .await
                .unwrap();
            assert_eq!(rows, 8);

            // The organisation's own switch beats the platform's.
            let blocked = async || upload_policy(&app, &org).await.unwrap().blocked_by;
            assert_eq!(blocked().await, Some(BlockedBy::Platform));
            sql("update organizations set uploads_enabled = true").await;
            assert_eq!(blocked().await, None);
            sql("update organizations set uploads_enabled = false").await;
            assert_eq!(blocked().await, Some(BlockedBy::Organization));
        })
        .await;
    }
}
