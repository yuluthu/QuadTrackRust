use std::collections::{HashMap, HashSet};

use laravel::db::seeder;
use laravel::model::create;
use laravel::prelude::*;
use rand::Rng;
use rand::seq::{IndexedRandom, SliceRandom};

use crate::models::{
    Club, ClubUser, Event, EventRoster, EventTeam, Game, GameOfficial, Position, RefereeTest, Role, Team, User,
    UserRefereeTest, UserRole,
};
use crate::support::{uk_places, venue};

const CLUBS: [&str; 4] = [
    "Northside Nomads",
    "Riverside Rovers",
    "Eastgate Eagles",
    "Westbrook Wolves",
];
const PLAYERS_PER_CLUB: usize = 20;
const ADMINS_PER_CLUB: usize = 2;
/// Players from each club put on its roster for each event: 70%.
const ROSTERED_PER_CLUB: usize = 14;

struct ClubTeam {
    team: i64,
    players: Vec<i64>,
}

/// Sample clubs, players, events and fixtures for trying the app out.
/// Adds a new set every run: use `migrate:fresh --seed` for a clean database.
#[seeder(without_events)]
pub async fn demo_data() -> laravel::Result<()> {
    let mut teams = Vec::new();
    let mut tests_of: HashMap<i64, Vec<i64>> = HashMap::new();

    for name in CLUBS {
        let location = uk_places().choose(&mut rand::rng()).cloned();
        let club = create!(Club {
            name,
            club_type: 1,
            location,
            active: true
        })
        .await?;
        // A club's first team shares its name, as when a club is made in the app...
        let team = create!(Team { name, club_id: club.id }).await?;
        let players: Vec<i64> = User::factory()
            .count(PLAYERS_PER_CLUB)
            .create()
            .await?
            .iter()
            .map(|user| user.id)
            .collect();

        for (index, &player) in players.iter().enumerate() {
            create!(ClubUser {
                club_id: club.id,
                user_id: player
            })
            .await?;

            if index < ADMINS_PER_CLUB {
                create!(UserRole {
                    user_id: player,
                    role_id: Role::CLUB_ADMIN,
                    club_id: club.id
                })
                .await?;
            }

            // Some referee tests, so game officials can be scheduled...
            for test in [
                RefereeTest::HEAD_REFEREE,
                RefereeTest::ASSISTANT_REFEREE,
                RefereeTest::FLAG_REFEREE,
            ] {
                if rand::rng().random_bool(0.5) {
                    create!(UserRefereeTest {
                        user_id: player,
                        referee_test_id: test
                    })
                    .await?;
                    tests_of.entry(player).or_default().push(test);
                }
            }
        }

        teams.push(ClubTeam { team: team.id, players });
    }

    let today = venue::now()?.date();

    // One finished, one under way today, one to come...
    for (name, start, days) in [
        ("Autumn Cup", today.checked_sub(1.month())?, 1),
        ("Winter League", today, 2),
        ("Spring Open", today.checked_add(1.month())?, 1),
    ] {
        let event = create!(Event {
            name,
            event_type: 1,
            date_start: start,
            date_end: start.checked_add((days - 1).days())?,
            // Enough for every game in a round to be played at once...
            pitches: (teams.len() / 2) as i32,
        })
        .await?;

        let mut rostered: Vec<Vec<i64>> = Vec::new();

        for club_team in &teams {
            create!(EventTeam {
                event_id: event.id,
                team_id: club_team.team,
                active: true
            })
            .await?;

            let mut picked = club_team.players.clone();
            picked.shuffle(&mut rand::rng());
            picked.truncate(ROSTERED_PER_CLUB);

            for (number, &player) in picked.iter().enumerate() {
                create!(EventRoster {
                    event_id: event.id,
                    team_id: club_team.team,
                    user_id: player,
                    shirt_number: number as i32 + 1,
                })
                .await?;
            }

            rostered.push(picked);
        }

        // Every team plays every other once (circle method): one round an hour from 10:00, a round's games all
        // kick off together and no team plays twice in a slot...
        let mut kick_off = start.at(10, 0, 0, 0);
        let mut order: Vec<Option<usize>> = (0..teams.len()).map(Some).collect();
        if order.len() % 2 == 1 {
            order.push(None);
        }
        let size = order.len();

        for _ in 1..size {
            let pairs: Vec<(usize, usize)> = (0..size / 2)
                .filter_map(|i| Some((order[i]?, order[size - 1 - i]?)))
                .collect();

            // Nobody officiates while playing or officiating another game in this slot...
            let mut busy: HashSet<i64> = pairs
                .iter()
                .flat_map(|&(a, b)| rostered[a].iter().chain(&rostered[b]).copied())
                .collect();

            for (pitch, &(a, b)) in pairs.iter().enumerate() {
                let game = create!(Game {
                    event_id: event.id,
                    team_a_id: teams[a].team,
                    team_b_id: teams[b].team,
                    start_time: kick_off,
                    pitch: pitch as i32 + 1,
                })
                .await?;

                // Officials come from the clubs not playing, so there's no conflict of interest...
                let mut pool: Vec<i64> = teams
                    .iter()
                    .enumerate()
                    .filter(|(index, _)| *index != a && *index != b)
                    .flat_map(|(_, club_team)| club_team.players.iter().copied())
                    .collect();
                pool.shuffle(&mut rand::rng());

                for position in &Position::ALL {
                    for slot in 1..=position.slots {
                        let official = pool.iter().copied().find(|player| {
                            !busy.contains(player)
                                && position
                                    .test
                                    .is_none_or(|test| tests_of.get(player).is_some_and(|tests| tests.contains(&test)))
                        });

                        // No one qualified and free: the slot stays empty for an admin to fill...
                        if let Some(official) = official {
                            create!(GameOfficial {
                                game_id: game.id,
                                user_id: official,
                                position: position.id,
                                slot
                            })
                            .await?;
                            busy.insert(official);
                        }
                    }
                }
            }

            kick_off = kick_off.checked_add(1.hour())?;
            // Keep the first team fixed and rotate the rest one place...
            let last = order.pop().flatten();
            order.insert(1, last);
        }
    }

    Ok(())
}
