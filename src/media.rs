use crate::{
    application::Cms,
    http::{Api, MISSING},
};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Multipart, Path, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use chacha20poly1305::aead::{OsRng, rand_core::RngCore};
use rustle_core::media::{Asset, MediaStore, media_type};
use subtle::ConstantTimeEq;

pub const MAX_UPLOAD: usize = 64 * 1024 * 1024;
const INVALID: (StatusCode, &str) = (StatusCode::BAD_REQUEST, "Choose one file up to 64 MiB.");
const STORAGE: (StatusCode, &str) = (
    StatusCode::SERVICE_UNAVAILABLE,
    "Check RustFS configuration and bucket permissions.",
);

pub fn protected(app: Router<Cms>) -> Router<Cms> {
    app.route(
        "/media",
        get(library)
            .post(upload)
            .layer(DefaultBodyLimit::max(MAX_UPLOAD + 8192)),
    )
}

pub fn public(app: Router<Cms>) -> Router<Cms> {
    app.route("/media/{id}/{name}", get(download))
}

fn storage(cms: &Cms) -> Api<&dyn MediaStore> {
    cms.media.as_deref().ok_or(STORAGE)
}

pub async fn library(State(cms): State<Cms>) -> Api<Json<Vec<Asset>>> {
    let keys = storage(&cms)?.list().await.map_err(|_| STORAGE)?;
    Ok(Json(
        keys.iter().filter_map(|key| Asset::from_key(key)).collect(),
    ))
}

async fn upload(State(db): State<Cms>, form: Multipart) -> Api<Json<Asset>> {
    receive(&db, form, None).await.map(Json)
}

pub async fn receive(cms: &Cms, mut form: Multipart, csrf: Option<&str>) -> Api<Asset> {
    let store = storage(cms)?;
    let mut verified = csrf.is_none();
    let mut file = None;
    while let Some(field) = form.next_field().await.map_err(|_| INVALID)? {
        if field.name() == Some("csrf") {
            let token = field.text().await.map_err(|_| INVALID)?;
            if let Some(expected) = csrf {
                verified = bool::from(token.as_bytes().ct_eq(expected.as_bytes()));
            }
        } else if let Some(raw) = field.file_name() {
            if file.is_some() {
                return Err(INVALID);
            }
            let name: String = raw
                .chars()
                .map(|c| {
                    if c.is_alphanumeric() || ".-_".contains(c) {
                        c
                    } else {
                        '-'
                    }
                })
                .collect();
            let bytes = field.bytes().await.map_err(|_| INVALID)?;
            if bytes.is_empty() || bytes.len() > MAX_UPLOAD {
                return Err(INVALID);
            }
            file = Some((name, bytes));
        }
    }
    if !verified {
        return Err((StatusCode::FORBIDDEN, "Invalid form."));
    }
    let (name, bytes) = file.ok_or(INVALID)?;
    let mut id = [0; 16];
    OsRng.fill_bytes(&mut id);
    let key = format!("{:032x}/{name}", u128::from_le_bytes(id));
    let asset = Asset::from_key(&key).ok_or(INVALID)?;
    cms.hooks
        .notify("media.before_upload", asset.kind, &asset.name, None);
    store.put(&key, &bytes).await.map_err(|_| STORAGE)?;
    cms.hooks
        .notify("media.after_upload", asset.kind, &asset.name, None);
    Ok(asset)
}

fn byte_range(request: &str, size: usize) -> Option<(usize, usize)> {
    let (start, end) = request.strip_prefix("bytes=")?.split_once('-')?;
    let last = size.checked_sub(1)?;
    let start = if start.is_empty() {
        return Some((
            size.saturating_sub(end.parse::<usize>().ok().filter(|n| *n != 0)?),
            last,
        ));
    } else {
        start.parse().ok()?
    };
    let end = if end.is_empty() {
        last
    } else {
        end.parse::<usize>().ok()?.min(last)
    };
    (start <= end).then_some((start, end))
}

async fn download(
    State(db): State<Cms>,
    Path((id, name)): Path<(String, String)>,
    headers: HeaderMap,
) -> Api<Response> {
    let key = format!("{id}/{name}");
    let asset = Asset::from_key(&key).ok_or(MISSING)?;
    let data = storage(&db)?
        .get(&key)
        .await
        .map_err(|_| STORAGE)?
        .ok_or(MISSING)?;
    db.hooks.notify("media.read", asset.kind, &name, None);
    let mut body = axum::body::Bytes::from(data);
    let size = body.len();
    let mut response = Response::builder()
        .header(header::CONTENT_TYPE, media_type(&name).1)
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .header(
            header::CONTENT_SECURITY_POLICY,
            "default-src 'none'; sandbox",
        )
        .header(header::ACCEPT_RANGES, "bytes");
    if asset.kind == "file" {
        let escaped: String = url::form_urlencoded::byte_serialize(name.as_bytes()).collect();
        response = response.header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename*=UTF-8''{escaped}"),
        );
    }
    if let Some(range) = headers.get(header::RANGE).and_then(|v| v.to_str().ok()) {
        let Some((start, end)) = byte_range(range, size) else {
            return Ok((
                StatusCode::RANGE_NOT_SATISFIABLE,
                [(header::CONTENT_RANGE, format!("bytes */{size}"))],
            )
                .into_response());
        };
        response = response
            .status(StatusCode::PARTIAL_CONTENT)
            .header(header::CONTENT_RANGE, format!("bytes {start}-{end}/{size}"));
        body = body.slice(start..=end);
    }
    response.body(body.into()).map_err(|_| INVALID)
}

#[test]
fn player_range_requests_are_bounded() {
    assert_eq!(byte_range("bytes=2-10", 6), Some((2, 5)));
    assert_eq!(byte_range("bytes=-3", 6), Some((3, 5)));
    assert_eq!(byte_range("bytes=0-", 6), Some((0, 5)));
    assert_eq!(byte_range("bytes=7-", 6), None);
    assert_eq!(byte_range("bytes=-0", 6), None);
}
