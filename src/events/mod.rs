use laravel::broadcast::{self, Broadcast, Channel};
use laravel::event::Event;
use laravel::prelude::*;
use serde::Serialize;
use serde_json::Value;

use crate::models::{Game, GameEvent};
use crate::support::clock::Clock;
use crate::support::scores;

/// A game's live state, published straight to Reverb whenever its clock or score changes.
#[derive(Event)]
#[event(broadcast(immediately))]
pub struct GameUpdated {
    pub event_id: i64,
    pub game: LiveGame,
}

#[derive(Clone, Debug, Serialize)]
pub struct LiveGame {
    pub game_id: i64,
    pub started: bool,
    pub finished: bool,
    pub clock: Clock,
    pub team_a_score: i64,
    pub team_b_score: i64,
    pub flag_catch_team_id: Option<i64>,
}

impl Broadcast for GameUpdated {
    fn broadcast_on(&self) -> laravel::Result<Vec<Channel>> {
        // Public: clocks and scores are shown to everyone, signed in or not.
        // "board" carries every event's games, for the home board that mixes events...
        Ok(vec![
            Channel::public(format!("events.{}", self.event_id))?,
            Channel::public("board")?,
        ])
    }

    fn broadcast_with(&self) -> laravel::Result<Value> {
        Ok(serde_json::to_value(&self.game)?)
    }
}

impl GameUpdated {
    /// Pushes the game's clock and score to everyone watching. Call it after the change is committed.
    pub async fn send(event_id: i64, game_id: i64) -> laravel::Result<()> {
        Self::publish(event_id, game_id, false).await
    }

    /// Like `send`, but skips the requesting tab, which reloads the game itself.
    pub async fn send_to_others(event_id: i64, game_id: i64) -> laravel::Result<()> {
        Self::publish(event_id, game_id, true).await
    }

    async fn publish(event_id: i64, game_id: i64, to_others: bool) -> laravel::Result<()> {
        let mut pending = broadcast::event(Self {
            event_id,
            game: Self::live(game_id).await?,
        });

        if to_others {
            pending = pending.to_others();
        }

        // The change is saved either way; a down websocket server only costs the live update...
        if let Err(error) = pending.await {
            laravel::report(error);
        }

        Ok(())
    }

    async fn live(game_id: i64) -> laravel::Result<LiveGame> {
        let game = Game::find(game_id).await?.or_abort(404)?;
        let flag_catch = GameEvent::flag_catch(game_id).await?;
        let scores = scores::for_game(game_id, None).await?;

        Ok(LiveGame {
            game_id,
            started: game.started_at.is_some(),
            finished: game.finished_at.is_some(),
            clock: Clock::of(game.clock_elapsed, game.clock_run_ms, game.clock_started_ms),
            team_a_score: scores.get(&game.team_a_id).copied().unwrap_or(0),
            team_b_score: scores.get(&game.team_b_id).copied().unwrap_or(0),
            flag_catch_team_id: flag_catch.map(|event| event.team_id),
        })
    }
}
