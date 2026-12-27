//! Who a call acts for (specs/013 R4). The organisation is the key's, never the
//! account's active one, so switching organisations in the browser does not
//! redirect an agent; leaving the organisation stops the key.

use acta_agents::api_keys::{
    ApiKeyScope, KeyRow, MASTERDATA_ABILITIES, PERSONAL_CEILING, is_unlimited, normalize_scopes,
};
use acta_platform::db::{self, FromRow};
use acta_platform::{App, Result};
use acta_rules::i18n::{AppLocale, DEFAULT_LOCALE};
use acta_rules::permissions::{Ability, Role, Standing, can};

#[derive(Clone, Debug)]
pub struct Principal {
    pub key: KeyRow,
    pub first_name: String,
    pub last_name: String,
    pub initials: String,
    pub org_name: String,
    pub personal: bool,
    /// Key rights ∩ role abilities.
    pub rights: Vec<ApiKeyScope>,
    /// Days back the key may write: min(key, organisation ceiling); `None` is
    /// the unlimited window of a personal organisation (specs/015).
    pub window_days: Option<i32>,
    pub locale: AppLocale,
}

impl Principal {
    pub fn user_id(&self) -> &str {
        &self.key.user_id
    }

    pub fn org_id(&self) -> &str {
        &self.key.org_id
    }

    pub fn may(&self, right: ApiKeyScope) -> bool {
        self.rights.contains(&right)
    }

    /// Changes entries at all; master data are another matter.
    pub fn can_write(&self) -> bool {
        self.may(ApiKeyScope::Describe) || self.may(ApiKeyScope::Book)
    }
}

/// The abilities a right needs; admin abilities never reach MCP (FR-030).
fn needs(right: ApiKeyScope) -> &'static [Ability] {
    match right {
        ApiKeyScope::Read | ApiKeyScope::Computer => &[Ability::EntriesReadOwn],
        ApiKeyScope::Describe => &[Ability::EntriesReadOwn, Ability::EntriesEditOwn],
        ApiKeyScope::Book => &[Ability::EntriesReadOwn, Ability::EntriesCreate, Ability::EntriesEditOwn],
        ApiKeyScope::Clock => &[Ability::AttendanceReadOwn, Ability::AttendanceManageOwn],
        ApiKeyScope::Masterdata => &MASTERDATA_ABILITIES,
    }
}

/// The principal of a verified key, or `None` when it may not act (→ 401).
pub async fn load_principal(app: &App, key: KeyRow) -> Result<Option<Principal>> {
    #[derive(FromRow)]
    struct Row {
        first_name: String,
        last_name: String,
        initials: String,
        locale: Option<String>,
        role: String,
        org_name: String,
        kind: String,
        default_locale: String,
        agent_access: bool,
        agent_write_window_max: i32,
    }
    let row: Option<Row> = db::query_as(
        "select u.first_name, u.last_name, u.initials, u.locale, m.role, o.name as org_name, o.kind,
                o.default_locale, o.agent_access, o.agent_write_window_max
         from memberships m
         join users u on u.id = m.user_id
         join organizations o on o.id = m.org_id
         where m.user_id = $1 and m.org_id = $2 and u.disabled_at is null",
    )
    .bind(&key.user_id)
    .bind(&key.org_id)
    .fetch_optional(&app.db)
    .await?;
    let Some(row) = row else { return Ok(None) };
    let personal = row.kind == "personal";
    if !personal && !row.agent_access {
        return Ok(None);
    }
    let Some(role) = Role::parse(&row.role) else { return Ok(None) };
    let standing = Standing { role, solo: personal, has_org: true, superadmin: false };
    let rights: Vec<ApiKeyScope> = normalize_scopes(&key.scopes)
        .into_iter()
        .filter(|right| needs(*right).iter().all(|ability| can(standing, *ability)))
        .collect();
    if !rights.contains(&ApiKeyScope::Read) {
        return Ok(None);
    }
    let ceiling = if personal { PERSONAL_CEILING } else { row.agent_write_window_max };
    let window_days = (!is_unlimited(&key, personal)).then(|| key.write_window_days.min(ceiling));
    let locale = row.locale.as_deref().and_then(AppLocale::parse);
    Ok(Some(Principal {
        key,
        first_name: row.first_name,
        last_name: row.last_name,
        initials: row.initials,
        org_name: row.org_name,
        personal,
        rights,
        window_days,
        locale: locale.or_else(|| AppLocale::parse(&row.default_locale)).unwrap_or(DEFAULT_LOCALE),
    }))
}

/// The client's name for `via` (R14): from the envelope, else the User-Agent,
/// else `client`.
pub fn client_name(from_envelope: Option<&str>, user_agent: Option<&str>) -> String {
    let raw = from_envelope.map(str::trim).filter(|name| !name.is_empty()).or_else(|| {
        let first = user_agent?.split_whitespace().next()?;
        first.split('/').next()
    });
    let known = |c: &char| c.is_ascii_alphanumeric() || "._/-".contains(*c);
    let clean: String = raw.unwrap_or_default().chars().filter(known).take(60).collect();
    if clean.is_empty() { "client".to_owned() } else { clean }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_client_is_named_by_the_envelope_then_by_the_user_agent() {
        assert_eq!(client_name(Some(" Claude Code <x> "), Some("curl/8")), "ClaudeCodex");
        assert_eq!(client_name(Some("  "), Some(" node-fetch/3.1 (x)")), "node-fetch");
        assert_eq!(client_name(None, Some("ä")), "client");
        assert_eq!(client_name(None, None), "client");
        assert_eq!(client_name(Some(&"x".repeat(80)), None).len(), 60);
    }
}
