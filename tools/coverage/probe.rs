//! Bardwidth 0.14.0 | Exercise the shipped title and genre metadata for an audit.
#![allow(dead_code)]

#[path = "../../src/game_titles.rs"]
mod game_titles;
#[path = "../../src/profile.rs"]
mod profile;
#[path = "../../src/steam_catalog.rs"]
mod steam_catalog;
#[path = "../../src/steam_tags.rs"]
mod steam_tags;

use serde::{Deserialize, Serialize};
use std::io::{self, Read};

#[derive(Deserialize)]
struct Request {
    name: String,
    appid: Option<u32>,
}

#[derive(Serialize)]
struct ResultRow {
    name: String,
    supplied_appid: Option<u32>,
    title_appid: Option<u32>,
    profile_appid: Option<u32>,
    metadata_available: bool,
    genre: Option<profile::GameGenre>,
    specific_genre: bool,
    gameplay_verified: bool,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut input = String::new();
    io::stdin()
        .take(4 * 1024 * 1024)
        .read_to_string(&mut input)?;
    let requests: Vec<Request> = serde_json::from_str(&input)?;
    if requests.len() > 50_000 {
        return Err("At most 50000 metadata requests are supported".into());
    }
    let rows: Vec<ResultRow> = requests
        .into_iter()
        .map(|request| {
            let title_appid = game_titles::app_id(&request.name);
            let profile_appid = request.appid.or(title_appid);
            let metadata = profile_appid.and_then(steam_catalog::bundled_profile);
            let genre = metadata.map(|value| value.genre);
            ResultRow {
                name: request.name,
                supplied_appid: request.appid,
                title_appid,
                profile_appid,
                metadata_available: metadata.is_some(),
                genre,
                specific_genre: genre.is_some_and(|genre| genre != profile::GameGenre::Auto),
                gameplay_verified: false,
            }
        })
        .collect();
    serde_json::to_writer(io::stdout(), &rows)?;
    Ok(())
}
