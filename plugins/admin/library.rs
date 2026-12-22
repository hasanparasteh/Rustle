use super::*;
use crate::media;
use axum::{Json, extract::Multipart};
use rustle_core::media::Asset;

async fn session(access: &Access, headers: HeaderMap) -> Api<User> {
    let user = access
        .sessions
        .user(&headers_for_session(headers))
        .await
        .ok_or(DENIED)?;
    if !user.role.allows(Permission::Write) {
        return Err(DENIED);
    }
    Ok(user)
}

pub(super) async fn upload(
    State(db): State<Cms>,
    Extension(access): Extension<Access>,
    headers: HeaderMap,
    form: Multipart,
) -> Api<Response> {
    let user = session(&access, headers.clone()).await?;
    let item = media::receive(&db, form, Some(&user.csrf)).await?;
    if headers
        .get("accept")
        .is_some_and(|v| v == "application/json")
    {
        Ok(Json(item).into_response())
    } else {
        Ok(Redirect::to("/admin?view=media").into_response())
    }
}

pub(super) async fn list(
    State(db): State<Cms>,
    Extension(access): Extension<Access>,
    headers: HeaderMap,
) -> Api<Json<Vec<Asset>>> {
    session(&access, headers).await?;
    media::library(State(db)).await
}

pub(super) async fn view(db: &Cms, user: &User) -> Api<Markup> {
    if db.media.is_none() {
        return Ok(html! {
            section {h1{ (t("Media")) } p{ (t("Connect a RustFS bucket to upload files.")) }}
        });
    }
    let items = media::library(State(db.clone())).await?.0;
    Ok(html! {
        section {
            h1 { (t("Media")) }
            form.tools action="/admin/files/upload" method="post" enctype="multipart/form-data" {
                (csrf(user))
                label { (t("Choose a file")) input type="file" name="file" required; }
                button.primary { (t("Upload")) }
            }
            p { (t("Anyone with the link can open an uploaded file.")) }
            div.media-grid{
                @for asset in items {
                    article{
                        @if asset.kind=="image"{
                            img src=(asset.url) alt=(asset.name) loading="lazy";
                        }
                        a href=(asset.url) target="_blank" rel="noopener" { (asset.name) }
                        input readonly value=(asset.url) dir="ltr" aria-label=(t("Link"));
                    }
                }
            }
        }
    })
}
