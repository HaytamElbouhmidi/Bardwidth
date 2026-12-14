//! Bardwidth v0.20.0 | Riot's documented local allgamedata response.
// https://developer.riotgames.com/docs/lol#game-client-api_live-client-data-api

use super::observation::{PlayerScores, PlayerState};
use serde::Deserialize;
use std::collections::BTreeMap;

const MAX_PLAYERS: usize = 64;
const MAX_EVENTS: usize = 8192;
const MAX_NAME: usize = 256;

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct MatchIdentity {
    pub player: String,
    pub champion: String,
    pub mode: String,
    pub map: Option<u32>,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Health {
    pub current: f64,
    pub maximum: f64,
}

impl Health {
    pub fn fraction(self) -> f32 {
        (self.current / self.maximum).min(1.0) as f32
    }
}

#[derive(Clone, Debug)]
pub(super) struct MatchEvent {
    pub id: u64,
    pub time: f64,
    pub local_takedown: bool,
}

#[derive(Clone, Debug)]
pub(super) struct Snapshot {
    pub identity: MatchIdentity,
    pub game_time: f64,
    pub health: Option<Health>,
    pub player_state: PlayerState,
    pub respawn_seconds: Option<f32>,
    pub scores: Option<PlayerScores>,
    pub event_history_available: bool,
    pub events: Vec<MatchEvent>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Names {
    riot_id: Option<String>,
    riot_id_game_name: Option<String>,
    riot_id_tag_line: Option<String>,
    summoner_name: Option<String>,
}

fn key(value: &str) -> Option<String> {
    let value = value.trim();
    (!value.is_empty() && value.len() <= MAX_NAME).then(|| value.to_lowercase())
}

impl Names {
    fn full_id(&self) -> Option<String> {
        if let Some(id) = self.riot_id.as_deref().and_then(key)
            && id
                .split_once('#')
                .is_some_and(|(name, tag)| !name.is_empty() && !tag.is_empty())
        {
            return Some(id);
        }
        let name = self.riot_id_game_name.as_deref().and_then(key)?;
        let tag = self.riot_id_tag_line.as_deref().and_then(key)?;
        key(&format!("{name}#{tag}"))
    }

    fn aliases(&self) -> Vec<String> {
        let mut names = Vec::new();
        for value in [
            self.full_id(),
            self.summoner_name.as_deref().and_then(key),
            self.riot_id_game_name.as_deref().and_then(key),
        ]
        .into_iter()
        .flatten()
        {
            if !names.contains(&value) {
                names.push(value);
            }
        }
        names
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ActivePlayer {
    #[serde(flatten)]
    names: Names,
    champion_stats: Option<RawHealth>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawHealth {
    current_health: Option<f64>,
    max_health: Option<f64>,
}

impl RawHealth {
    fn validated(self) -> Option<Health> {
        let current = self.current_health?;
        let maximum = self.max_health?;
        (current.is_finite() && maximum.is_finite() && current >= 0.0 && maximum > 0.0)
            .then_some(Health { current, maximum })
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Player {
    #[serde(flatten)]
    names: Names,
    champion_name: String,
    is_dead: Option<bool>,
    respawn_timer: Option<f64>,
    scores: Option<RawScores>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawScores {
    kills: u32,
    deaths: u32,
    assists: u32,
    creep_score: u32,
}

impl From<&RawScores> for PlayerScores {
    fn from(value: &RawScores) -> Self {
        Self {
            kills: value.kills,
            deaths: value.deaths,
            assists: value.assists,
            creep_score: value.creep_score,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Event {
    #[serde(rename = "EventID")]
    id: u64,
    #[serde(rename = "EventName")]
    name: String,
    #[serde(rename = "EventTime")]
    time: f64,
    killer_name: Option<String>,
    #[serde(default)]
    assisters: Vec<String>,
}

#[derive(Default, Deserialize)]
struct Events {
    #[serde(rename = "Events")]
    entries: Option<Vec<Event>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GameData {
    game_time: f64,
    game_mode: String,
    map_number: Option<u32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Response {
    active_player: ActivePlayer,
    all_players: Vec<Player>,
    events: Option<Events>,
    game_data: GameData,
}

pub(super) fn parse_snapshot(bytes: &[u8]) -> Option<Snapshot> {
    let response: Response = serde_json::from_slice(bytes).ok()?;
    let time = response.game_data.game_time;
    let event_entries = response.events.and_then(|events| events.entries);
    let event_history_available = event_entries.is_some();
    let event_entries = event_entries.unwrap_or_default();
    if !time.is_finite()
        || time < 0.0
        || std::time::Duration::try_from_secs_f64(time).is_err()
        || response.all_players.is_empty()
        || response.all_players.len() > MAX_PLAYERS
        || event_entries.len() > MAX_EVENTS
    {
        return None;
    }
    let active = &response.active_player.names;
    let full_id = active.full_id();
    let legacy = active.summoner_name.as_deref().and_then(key);
    let mut matched = response
        .all_players
        .iter()
        .enumerate()
        .filter(|(_, player)| {
            if let Some(id) = full_id.as_ref() {
                player.names.full_id().as_ref() == Some(id)
            } else {
                legacy
                    .as_ref()
                    .is_some_and(|name| player.names.aliases().contains(name))
            }
        });
    let (local_index, player) = matched.next()?;
    if matched.next().is_some() {
        return None;
    }
    let aliases: Vec<_> = response
        .all_players
        .iter()
        .map(|p| p.names.aliases())
        .collect();
    let local_actor = |name: &str| {
        let Some(name) = key(name) else { return false };
        let mut matches = aliases
            .iter()
            .enumerate()
            .filter(|(_, names)| names.contains(&name));
        matches
            .next()
            .is_some_and(|(index, _)| index == local_index)
            && matches.next().is_none()
    };
    let dead = player.is_dead?;
    let respawn_seconds = player
        .respawn_timer
        .filter(|value| value.is_finite() && *value > 0.0 && *value <= f64::from(f32::MAX))
        .map(|value| value as f32)
        .filter(|_| dead);
    let player_state = if !dead {
        PlayerState::Alive
    } else if respawn_seconds.is_some() {
        PlayerState::Respawning
    } else {
        PlayerState::Dead
    };
    let mut events = BTreeMap::<u64, MatchEvent>::new();
    for event in event_entries {
        if !event.time.is_finite() || event.time < 0.0 || event.time > time {
            continue;
        }
        let local_takedown = event.name == "ChampionKill"
            && event.assisters.len() <= MAX_PLAYERS
            && (event.killer_name.as_deref().is_some_and(&local_actor)
                || event.assisters.iter().any(|name| local_actor(name)));
        events
            .entry(event.id)
            .and_modify(|old| {
                // A conflicting duplicate identifier is not independent event evidence.
                old.local_takedown = false;
            })
            .or_insert(MatchEvent {
                id: event.id,
                time: event.time,
                local_takedown,
            });
    }
    Some(Snapshot {
        identity: MatchIdentity {
            player: full_id.or(legacy)?,
            champion: key(&player.champion_name)?,
            mode: key(&response.game_data.game_mode)?,
            map: response.game_data.map_number,
        },
        game_time: time,
        health: response
            .active_player
            .champion_stats
            .and_then(RawHealth::validated),
        player_state,
        respawn_seconds,
        scores: player.scores.as_ref().map(PlayerScores::from),
        event_history_available,
        events: events.into_values().collect(),
    })
}

#[cfg(test)]
pub(super) fn parse_health(bytes: &[u8]) -> Option<f32> {
    let player: ActivePlayer = serde_json::from_slice(bytes).ok()?;
    Some(player.champion_stats?.validated()?.fraction())
}

#[cfg(test)]
pub(super) mod fixtures {
    use serde_json::{Value, json};

    pub fn response(time: f64, health: f64) -> Value {
        json!({
            "activePlayer": {
                "riotId": "Local Player#TEST", "summonerName": "Local Player",
                "championStats": {"currentHealth": health, "maxHealth": 1000.0}
            },
            "allPlayers": [{
                "riotId": "Local Player#TEST", "riotIdGameName": "Local Player",
                "summonerName": "Local Player", "championName": "Annie",
                "isDead": false, "respawnTimer": 0.0,
                "scores": {"kills": 0, "deaths": 0, "assists": 0, "creepScore": 0}
            }],
            "events": {"Events": [{"EventID": 0, "EventName": "GameStart", "EventTime": 0.0}]},
            "gameData": {"gameTime": time, "gameMode": "ARAM", "mapNumber": 12}
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn modern_identity_is_exact_and_event_names_must_be_unique() {
        let mut value = fixtures::response(30.0, 700.0);
        let mut other = value["allPlayers"][0].clone();
        other["riotId"] = json!("Local Player#OTHER");
        value["allPlayers"].as_array_mut().unwrap().push(other);
        value["events"]["Events"] = json!([
            {"EventID": 1, "EventName": "ChampionKill", "EventTime": 29.5, "KillerName": "Local Player"},
            {"EventID": 2, "EventName": "ChampionKill", "EventTime": 29.7, "KillerName": "Local Player#TEST"}
        ]);
        let snapshot = parse_snapshot(&serde_json::to_vec(&value).unwrap()).unwrap();
        assert_eq!(snapshot.identity.player, "local player#test");
        assert!(!snapshot.events[0].local_takedown);
        assert!(snapshot.events[1].local_takedown);
        value["activePlayer"]
            .as_object_mut()
            .unwrap()
            .remove("riotId");
        assert!(parse_snapshot(&serde_json::to_vec(&value).unwrap()).is_none());
    }

    #[test]
    fn current_roster_state_does_not_use_another_player_or_missing_health() {
        let mut value = fixtures::response(30.0, 0.0);
        value["allPlayers"][0]["isDead"] = json!(true);
        value["allPlayers"][0]["respawnTimer"] = json!(17.5);
        value["activePlayer"]["championStats"]["maxHealth"] = json!(0);
        let snapshot = parse_snapshot(&serde_json::to_vec(&value).unwrap()).unwrap();
        assert_eq!(snapshot.player_state, PlayerState::Respawning);
        assert_eq!(snapshot.respawn_seconds, Some(17.5));
        assert!(snapshot.health.is_none());
        value["activePlayer"]["riotId"] = json!("Spectator#OTHER");
        assert!(parse_snapshot(&serde_json::to_vec(&value).unwrap()).is_none());
    }

    #[test]
    fn future_events_conflicting_ids_and_unrelated_kills_do_not_become_local_action() {
        let mut value = fixtures::response(30.0, 700.0);
        value["events"]["Events"] = json!([
            {"EventID": 1, "EventName": "ChampionKill", "EventTime": 31.0, "KillerName": "Local Player"},
            {"EventID": 2, "EventName": "ChampionKill", "EventTime": 29.0, "KillerName": "Other Player"},
            {"EventID": 3, "EventName": "ChampionKill", "EventTime": 29.0, "KillerName": "Local Player"},
            {"EventID": 3, "EventName": "ChampionKill", "EventTime": 29.2, "KillerName": "Other Player"},
            {"EventID": 4, "EventName": "ChampionKill", "EventTime": 29.8, "KillerName": "Other Player", "Assisters": ["Local Player"]}
        ]);
        let snapshot = parse_snapshot(&serde_json::to_vec(&value).unwrap()).unwrap();
        assert_eq!(snapshot.events.len(), 3);
        assert!(!snapshot.events[0].local_takedown);
        assert!(!snapshot.events[1].local_takedown);
        assert!(snapshot.events[2].local_takedown);
    }

    #[test]
    fn only_an_actual_event_array_is_an_available_history() {
        let mut value = fixtures::response(30.0, 700.0);
        value.as_object_mut().unwrap().remove("events");
        assert!(
            !parse_snapshot(&serde_json::to_vec(&value).unwrap())
                .unwrap()
                .event_history_available
        );
        for events in [json!(null), json!({}), json!({"Events": null})] {
            value["events"] = events;
            assert!(
                !parse_snapshot(&serde_json::to_vec(&value).unwrap())
                    .unwrap()
                    .event_history_available
            );
        }
        value["events"] = json!({"Events": []});
        let empty = parse_snapshot(&serde_json::to_vec(&value).unwrap()).unwrap();
        assert!(empty.event_history_available);
        assert!(empty.events.is_empty());
    }

    #[test]
    fn invalid_and_unbounded_response_shapes_are_unavailable() {
        for value in [-1.0, 1e100] {
            let mut response = fixtures::response(30.0, 700.0);
            response["gameData"]["gameTime"] = json!(value);
            assert!(parse_snapshot(&serde_json::to_vec(&response).unwrap()).is_none());
        }
        let mut value = fixtures::response(30.0, 700.0);
        value["allPlayers"][0]
            .as_object_mut()
            .unwrap()
            .remove("isDead");
        assert!(parse_snapshot(&serde_json::to_vec(&value).unwrap()).is_none());
        let mut value = fixtures::response(30.0, 700.0);
        value["allPlayers"] = json!(vec![value["allPlayers"][0].clone(); MAX_PLAYERS + 1]);
        assert!(parse_snapshot(&serde_json::to_vec(&value).unwrap()).is_none());
    }
}
