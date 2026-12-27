//! The organisation's logo (`org.deleteLogo`, `/api/org/logo` and `/api/org/logo/<slug>`).

use acta_platform::db;
use acta_platform::storage::{Object, logo_key, logo_key_from_path};
use acta_platform::{Actor, App, Error, Result};
use acta_rules::i18n::Text;
use bytes::Bytes;

/// Media type and the ending of the stored file.
const ALLOWED_TYPES: [(&str, &str); 3] =
    [("image/png", ".png"), ("image/jpeg", ".jpg"), ("image/webp", ".webp")];
pub(crate) const MAX_BYTES: usize = 2 * 1024 * 1024;

fn org(user: &Actor) -> Result<&str> {
    user.org_id.as_deref().ok_or_else(|| Error::forbidden(Text::same("No organization")))
}

async fn logo_path(app: &App, org_id: &str) -> Result<Option<String>> {
    let row: Option<(Option<String>,)> = db::query_as("select logo_path from organizations where id = $1")
        .bind(org_id)
        .fetch_optional(&app.db)
        .await?;
    Ok(row.and_then(|(path,)| path).filter(|path| !path.is_empty()))
}

async fn set_logo_path(app: &App, org_id: &str, path: Option<&str>) -> Result<()> {
    db::query("update organizations set logo_path = $2 where id = $1")
        .bind(org_id)
        .bind(path)
        .execute(&app.db)
        .await?;
    Ok(())
}

/// The logo of the active organisation and its media type.
pub async fn read(app: &App, user: &Actor) -> Result<(Object, &'static str)> {
    let path = logo_path(app, org(user)?).await?;
    picture(app, path).await
}

/// The logo at the address of an organisation, for everybody (specs/020). A
/// personal space has no such page.
pub async fn at_door(app: &App, slug: &str) -> Result<(Object, &'static str)> {
    let path: Option<Option<String>> =
        db::query_scalar("select logo_path from organizations where slug = $1 and kind = 'team'")
            .bind(slug)
            .fetch_optional(&app.db)
            .await?;
    picture(app, path.flatten().filter(|path| !path.is_empty())).await
}

async fn picture(app: &App, path: Option<String>) -> Result<(Object, &'static str)> {
    let path = path.ok_or_else(|| Error::not_found(Text::same("No logo")))?;
    let object = app.storage.get(&logo_key_from_path(&path)).await?;
    let object = object.ok_or_else(|| Error::not_found(Text::same("Logo file not found")))?;
    let path = path.to_lowercase();
    let mime =
        ALLOWED_TYPES.iter().find(|(_, ext)| path.ends_with(ext)).map_or("image/png", |(mime, _)| mime);
    Ok((object, mime))
}

/// `size` is that of the whole file; `data` may end early when it is too large.
pub async fn replace(app: &App, user: &Actor, mime_type: &str, size: usize, data: Bytes) -> Result<()> {
    let org_id = org(user)?;
    let mime_type = mime_type.to_lowercase();
    let Some((mime_type, ext)) = ALLOWED_TYPES.iter().find(|(mime, _)| *mime == mime_type) else {
        return Err(Error::invalid(Text::new(
            "Nur PNG, JPG und WEBP erlaubt",
            "Only PNG, JPG and WEBP are allowed",
        )));
    };
    if size > MAX_BYTES {
        return Err(Error::invalid(Text::new("Datei zu groß (max. 2 MB)", "File too large (max. 2 MB)")));
    }
    let old = logo_path(app, org_id).await?.map(|path| logo_key_from_path(&path));
    let key = logo_key(org_id, ext);
    app.storage.put(&key, data, mime_type).await?;
    set_logo_path(app, org_id, Some(&key)).await?;
    // Last, so a failed upload leaves the old logo; the same type has the same key.
    match old {
        Some(old) if old != key => app.storage.delete(&old).await,
        _ => Ok(()),
    }
}

pub async fn delete(app: &App, user: &Actor) -> Result<()> {
    let org_id = org(user)?;
    if let Some(old) = logo_path(app, org_id).await? {
        app.storage.delete(&logo_key_from_path(&old)).await?;
    }
    set_logo_path(app, org_id, None).await
}
