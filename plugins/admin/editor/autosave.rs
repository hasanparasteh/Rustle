use super::*;
use std::cell::Cell;
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{FormData, RequestInit, Response, UrlSearchParams};

thread_local! {
    static DIRTY:Cell<bool>=const{Cell::new(false)};
    static SENDING:Cell<bool>=const{Cell::new(false)};
}

fn status(name: &str) {
    let label = by_id("editing");
    label.set_text_content(label.get_attribute(name).as_deref())
}

pub fn changed() {
    insights::changed();
    if !DIRTY.replace(true) {
        status("data-dirty")
    }
}

async fn send() -> Result {
    let editor: HtmlFormElement = by_id("editor").unchecked_into();
    let form = FormData::new_with_form(&editor)?;
    let fields = UrlSearchParams::new_with_str_sequence_sequence(&form)?;
    fields.set("action", "autosave");
    if post(&fields).await?.status() != 204 {
        return Err("Autosave failed".into());
    }
    Ok(())
}

pub fn fields(action: &str) -> Result<UrlSearchParams> {
    let params = UrlSearchParams::new()?;
    let csrf: HtmlInputElement = field(&by_id("editor"), "csrf");
    params.set("csrf", &csrf.value());
    params.set("action", action);
    Ok(params)
}

pub async fn post(fields: &UrlSearchParams) -> Result<Response> {
    let init = RequestInit::new();
    init.set_method("POST");
    init.set_body_opt_url_search_params(Some(fields));
    let promise = web_sys::window()
        .unwrap()
        .fetch_with_str_and_init("/admin", &init);
    JsFuture::from(promise).await?.dyn_into()
}

pub fn start() -> Result {
    let timer = Closure::<dyn Fn()>::new(|| {
        if SENDING.get() || !DIRTY.replace(false) {
            return;
        }
        SENDING.set(true);
        spawn_local(async {
            if send().await.is_err() {
                DIRTY.set(true);
                status("data-failed");
            } else if !DIRTY.get() {
                status("data-saved");
            }
            SENDING.set(false);
        })
    });
    web_sys::window()
        .unwrap()
        .set_interval_with_callback_and_timeout_and_arguments_0(
            timer.as_ref().unchecked_ref(),
            5000,
        )?;
    timer.forget();
    Ok(())
}
