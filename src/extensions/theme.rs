use super::{Api, Cms, Json, State, StatusCode, database_error, package};
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Theme {
    pub name: String,
    pub ssr: bool,
    pub cache_seconds: u16,
}
impl Default for Theme {
    fn default() -> Self {
        Self {
            name: "Rustle".into(),
            ssr: true,
            cache_seconds: 30,
        }
    }
}

pub async fn current(db: &Cms) -> Api<Theme> {
    let theme = db
        .setting::<Theme>("theme")
        .await
        .map_err(database_error)?
        .unwrap_or_default();
    if package("themes", &theme.name).is_some_and(|p| p.ready) {
        Ok(theme)
    } else {
        Ok(Theme::default())
    }
}

pub async fn active(State(db): State<Cms>) -> Api<Json<Theme>> {
    current(&db).await.map(Json)
}

pub async fn activate(State(db): State<Cms>, Json(theme): Json<Theme>) -> Api<Json<Theme>> {
    if !package("themes", &theme.name).is_some_and(|p| p.ready) {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "Install a complete theme before activating it.",
        ));
    }
    db.save_setting("theme", &theme)
        .await
        .map_err(database_error)?;
    db.hooks
        .notify("theme.activated", "themes", &theme.name, None);
    Ok(Json(theme))
}
