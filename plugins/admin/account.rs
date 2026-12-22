use super::*;
use crate::admin::roles::ROLES;

fn confirm(factor: bool) -> Markup {
    html! {
        label {
            (t("Current password"))
            input name="password" type="password" autocomplete="current-password" required;
        }
        @if factor {
            label {
                (t("Authenticator code"))
                input name="code" inputmode="numeric" autocomplete="one-time-code" pattern="[0-9]{6}" required;
            }
        }
    }
}

pub(super) async fn account(db: &Cms, user: &User) -> Api<Markup> {
    if !user.local {
        return Ok(html! {
            section.narrow {
                h1 { (user.name) }
                p { (t(user.role.label())) }
                p { (t("Managed by your identity provider.")) }
            }
        });
    }
    let (email, factor) = auth::profile(db, user).await?;
    Ok(html! {
        section.narrow {
            h1 { (t("Account")) }
            p { (t(user.role.label())) }
            form method="post" action="/admin" {
                (csrf(user))
                label {
                    (t("Username"))
                    input name="username" value=(user.name) autocomplete="username" required;
                }
                label {
                    (t("Email"))
                    input type="email" name="email" value=(email) autocomplete="email" required;
                }
                label {
                    (t("New password"))
                    input type="password" name="new_password" minlength="15" autocomplete="new-password";
                }
                (confirm(factor))
                button.primary name="action" value="update" { (t("Save")) }
            }
            hr;
            h2 { (t("Two-factor authentication")) }
            form method="post" action="/admin" {
                (csrf(user))
                @if factor {
                    p.good { (t("Active")) }
                    (confirm(true))
                    button name="action" value="factor-off" { (t("Disable")) }
                } @else {
                    button name="action" value="enroll" { (t("Set up Google Authenticator")) }
                }
            }
        }
    })
}

fn role_select(selected: Role) -> Markup {
    html! {
        label {
            (t("Role"))
            select name="role" {
                @for role in ROLES {
                    option value=(json!(role).as_str().unwrap()) selected[selected==role] {
                        (t(role.label()))
                    }
                }
            }
        }
    }
}

pub(super) async fn users(
    db: &Cms,
    access: &Access,
    headers: HeaderMap,
    user: &User,
) -> Api<Markup> {
    let accounts = auth::submit(db, access, headers, json!({"action":"users"})).await?;
    let (_, factor) = auth::profile(db, user).await?;
    Ok(html! {
        section.narrow {
            h1 { (t("Users")) }
            @for (i,account) in accounts.as_array().ok_or(BAD)?.iter().enumerate() {
                @let name=account["username"].as_str().ok_or(BAD)?;
                @let role:Role=serde_json::from_value(account["role"].clone()).map_err(|_|BAD)?;
                @if i==0 {
                    div.team { span { (name) } (t("Owner")) }
                } @else {
                    details {
                        summary { (name) " · " (t(role.label())) }
                        form action="/admin" method="post" {
                            (csrf(user))
                            input type="hidden" name="username" value=(name);
                            p { (account["email"].as_str().unwrap_or_default()) }
                            (role_select(role))
                            (confirm(factor))
                            button name="action" value="manage" { (t("Change role")) }
                            details {
                                summary { (t("Remove")) }
                                button.danger name="action" value="remove-user" { (t("Permanently delete")) }
                            }
                        }
                    }
                }
            }
            hr;
            h2 { (t("Add user")) }
            form action="/admin" method="post" {
                (csrf(user))
                label { (t("Username")) input name="username" required; }
                label { (t("Email")) input type="email" name="email" required; }
                (role_select(Role::Viewer))
                label {
                    (t("Initial password"))
                    input type="password" name="initial_password" minlength="15" autocomplete="new-password" required;
                }
                (confirm(factor))
                button.primary name="action" value="create" { (t("Add user")) }
            }
        }
    })
}

fn enrollment(user: &User, data: Value) -> Response {
    document(
        "account",
        t("Two-factor authentication"),
        html! {
            (nav("account",user))
            main {
                form.narrow #pair method="post" action="/admin" {
                    (csrf(user))
                    h1 { (t("Two-factor authentication")) }
                    p { (t("Scan with Google Authenticator and enter the six-digit code.")) }
                    img src=(format!("data:image/png;base64,{}",data["qr"].as_str().unwrap_or_default()))
                        alt="Authenticator QR" width="220";
                    code dir="ltr" { (data["secret"].as_str().unwrap_or_default()) }
                    (confirm(true))
                    button.primary name="action" value="factor-on" { (t("Enable")) }
                }
            }
        },
    )
}

pub(super) async fn update(
    db: &Cms,
    access: &Access,
    headers: HeaderMap,
    user: &User,
    fields: &Fields,
) -> Api<Response> {
    let field = |key: &str| fields.get(key).map(String::as_str).unwrap_or_default();
    let action = match field("action") {
        "factor-on" => "enable",
        "factor-off" => "disable",
        "remove-user" => "manage",
        other => other,
    };
    let input = json!({
        "action":action,"profile":{"username":field("username"),"email":field("email")},
        "username":field("username"),"role":fields.get("role"),
        "password":field("password"),"code":field("code"),
        "new_password":field("new_password"),"initial_password":field("initial_password"),
        "remove":field("action")=="remove-user"
    });
    let data = auth::submit(db, access, headers, input).await?;
    if action == "enroll" {
        return Ok(enrollment(user, data));
    }
    if matches!(action, "manage" | "create") {
        return Ok(Redirect::to("/admin?view=users").into_response());
    }
    let token = data["token"].as_str().ok_or(BAD)?;
    let response = if let Some(code) = data["recovery"].as_str() {
        document(
            "account",
            t("Recovery code"),
            html! {
                main {
                    section.auth {
                        (brand())
                        h1 { (t("Recovery code")) }
                        p { (t("Keep this one-time code somewhere safe.")) }
                        code dir="ltr" { (code) }
                        footer { a href="/admin?view=account"{ (t("Continue")) } }
                    }
                }
            },
        )
    } else {
        Redirect::to("/admin?view=account").into_response()
    };
    Ok(with_cookie(token, response))
}
