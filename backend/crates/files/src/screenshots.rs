//! Screenshots of the screen capture.
//! Everything here is refused while the organisation has them switched off.

use acta_platform::db;
use acta_platform::ids::new_id;
use acta_platform::storage::screenshot_key;
use acta_platform::{Actor, App, Result, now_ms};
use bytes::Bytes;
use futures::future::join_all;

use crate::files::{Mode, Screenshot, require_screenshots, screenshot_for};

/// Own screenshots, the newest first: those of a range, both ends included, or
/// the latest 200.
pub async fn list(app: &App, user: &Actor, range: Option<(i64, i64)>) -> Result<Vec<Screenshot>> {
    let org_id = user.org()?;
    require_screenshots(app, org_id).await?;
    Ok(db::query_as(
        "select id, user_id, org_id, project_id, captured_at, width, height, size from screenshots
         where user_id = $1 and org_id = $2
           and ($3::int8 is null or captured_at >= $3) and ($4::int8 is null or captured_at <= $4)
         order by captured_at desc, id limit $5",
    )
    .bind(&user.id)
    .bind(org_id)
    .bind(range.map(|r| r.0))
    .bind(range.map(|r| r.1))
    .bind(range.is_none().then_some(200_i64))
    .fetch_all(&app.db)
    .await?)
}

/// A captured image; the upload rules are asked before.
pub async fn create(
    app: &App,
    user: &Actor,
    project_id: Option<&str>,
    (width, height): (i32, i32),
    data: Bytes,
) -> Result<String> {
    let id = new_id("sc");
    let size = i32::try_from(data.len())?;
    app.storage.put(&screenshot_key(&id), data, "image/jpeg").await?;
    db::query(
        "insert into screenshots (id, user_id, org_id, project_id, captured_at, width, height, size)
         values ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind(&id)
    .bind(&user.id)
    .bind(user.org()?)
    .bind(project_id)
    .bind(now_ms())
    .bind(width)
    .bind(height)
    .bind(size)
    .execute(&app.db)
    .await?;
    Ok(id)
}

pub async fn delete(app: &App, user: &Actor, id: &str) -> Result<()> {
    require_screenshots(app, user.org()?).await?;
    screenshot_for(app, id, user, Mode::Write).await?;
    db::query("delete from screenshots where id = $1").bind(id).execute(&app.db).await?;
    app.storage.delete(&screenshot_key(id)).await
}

/// Own screenshots captured in [from, before]; both ends optional. Returns how
/// many went.
pub async fn delete_range(app: &App, user: &Actor, from: Option<i64>, before: Option<i64>) -> Result<usize> {
    let org_id = user.org()?;
    require_screenshots(app, org_id).await?;
    let ids: Vec<(String,)> = db::query_as(
        "delete from screenshots where user_id = $1 and org_id = $2
           and ($3::int8 is null or captured_at >= $3) and ($4::int8 is null or captured_at <= $4)
         returning id",
    )
    .bind(&user.id)
    .bind(org_id)
    .bind(from)
    .bind(before)
    .fetch_all(&app.db)
    .await?;
    let files = ids.iter().map(async |(id,)| {
        // The rows are gone: a file that stays is only space.
        if let Err(e) = app.storage.delete(&screenshot_key(id)).await {
            tracing::warn!(id, error = %e, "screenshot not deleted");
        }
    });
    join_all(files).await;
    Ok(ids.len())
}
