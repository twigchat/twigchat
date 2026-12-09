use std::sync::Arc;

use reqwest::{Method, StatusCode};
use serde::Deserialize;
use tauri::State;

use super::Chat;
use crate::sign_in::Accounts;

const NAMED_COLORS: &[&str] = &[
    "blue",
    "blue_violet",
    "cadet_blue",
    "chocolate",
    "coral",
    "dodger_blue",
    "firebrick",
    "golden_rod",
    "green",
    "hot_pink",
    "orange_red",
    "red",
    "sea_green",
    "spring_green",
    "yellow_green",
];
const INACTIVE: &str = "The Twitch account changed. Run /color again.";
const READ_ERROR: &str = "Couldn't read your Twitch name color.";
const WRITE_ERROR: &str =
    "Couldn't confirm the change. Use /color to check your current name color.";

fn twitch_color(input: &str) -> Result<String, String> {
    if input.len() == 7
        && input.starts_with('#')
        && input[1..].bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Ok(input.to_ascii_uppercase());
    }

    NAMED_COLORS
        .iter()
        .find(|name| {
            name.eq_ignore_ascii_case(input) || name.replace('_', "").eq_ignore_ascii_case(input)
        })
        .map(|name| (*name).to_owned())
        .ok_or_else(|| {
            format!(
                "Choose a Twitch color: {}. Prime or Turbo viewers can also use #RRGGBB.",
                NAMED_COLORS.join(", ")
            )
        })
}

#[derive(Deserialize)]
struct ChatColors {
    data: Vec<UserColor>,
}

#[derive(Deserialize)]
struct UserColor {
    user_id: String,
    color: String,
}

#[tauri::command]
pub(crate) async fn viewer_chat_color(
    chat: State<'_, Chat>,
    accounts: State<'_, Arc<Accounts>>,
    viewer_id: String,
    generation: u64,
    color: Option<String>,
) -> Result<String, String> {
    let session = accounts
        .remembered
        .viewer_session(&viewer_id)
        .filter(|session| session.generation == generation)
        .ok_or(INACTIVE)?;
    let color = color.as_deref().map(twitch_color).transpose()?;
    let token = session
        .access_token(&accounts.remembered)
        .await
        .ok_or(INACTIVE)?;
    let method = if color.is_some() {
        Method::PUT
    } else {
        Method::GET
    };
    let mut request = chat
        .helix
        .request(method, "chat/color", &token)
        .query(&[("user_id", &viewer_id)]);
    if let Some(color) = &color {
        request = request.query(&[("color", color)]);
    }
    let failure = if color.is_some() {
        WRITE_ERROR
    } else {
        READ_ERROR
    };
    let response = request.send().await.map_err(|_| failure)?;
    session.current().ok_or(INACTIVE)?;

    match (color, response.status()) {
        (Some(value), StatusCode::NO_CONTENT) => Ok(value),
        (None, StatusCode::OK) => {
            let colors = response.json::<ChatColors>().await.map_err(|_| READ_ERROR)?;
            session.current().ok_or(INACTIVE)?;
            colors.data.into_iter().find(|user| user.user_id == viewer_id)
                .map(|user| user.color).ok_or_else(|| READ_ERROR.into())
        }
        (Some(_), StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN) =>
            Err("Authorize this viewer again under Account → Twitch accounts to change your name color.".into()),
        (Some(value), StatusCode::BAD_REQUEST) if value.starts_with('#') =>
            Err("Twitch declined that hex color. Try a named color such as blue. Custom colors require Prime or Turbo.".into()),
        (_, StatusCode::TOO_MANY_REQUESTS) => Err("Twitch's request limit was reached. Try again later.".into()),
        _ => Err(failure.into()),
    }
}
