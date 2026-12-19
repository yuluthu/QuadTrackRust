use std::collections::{HashMap, HashSet};

use app::models::{
    Club, ClubUser, Event, EventRoster, EventTeam, Game, GameOfficial, Position, Role, Team, UserRefereeTest, UserRole,
};
use app::seeders;
use laravel::db;
use laravel::testing::prelude::*;

#[laravel::test]
async fn it_seeds_clubs_players_events_rosters_and_games(app: Application) -> laravel::Result<()> {
    app.seed(seeders::demo_data).await;

    assert_eq!(Club::query().count().await?, 4);
    assert_eq!(ClubUser::query().count().await?, 80);
    assert_eq!(
        UserRole::query()
            .filter(UserRole::role_id.eq(Role::CLUB_ADMIN))
            .count()
            .await?,
        8
    );
    assert_eq!(Event::query().count().await?, 3);
    assert_eq!(EventTeam::query().count().await?, 12);
    // 14 of each club's 20 players, for each of the 4 teams at each of the 3 events...
    assert_eq!(EventRoster::query().count().await?, 168);
    // Round robin of 4 teams: 6 games per event...
    let games = Game::query().get().await?;
    assert_eq!(games.len(), 18);

    // ...in 3 hourly slots of 2 games, with every pairing once and no team twice in a slot...
    for event in Event::query().get().await? {
        assert_eq!(event.pitches, 2);
        let at_event: Vec<&Game> = games.iter().filter(|game| game.event_id == event.id).collect();
        let mut slots: HashMap<String, Vec<&Game>> = HashMap::new();
        for game in &at_event {
            slots.entry(game.start_time.to_string()).or_default().push(game);
        }

        assert_eq!(slots.len(), 3);
        for slot in slots.values() {
            let mut pitches: Vec<i32> = slot.iter().map(|game| game.pitch).collect();
            pitches.sort();
            assert_eq!(pitches, [1, 2]);
            let teams: HashSet<i64> = slot.iter().flat_map(|game| [game.team_a_id, game.team_b_id]).collect();
            assert_eq!(teams.len(), 4);
        }

        let pairings: HashSet<(i64, i64)> = at_event
            .iter()
            .map(|game| (game.team_a_id.min(game.team_b_id), game.team_a_id.max(game.team_b_id)))
            .collect();
        assert_eq!(pairings.len(), 6);
    }

    // Officials: qualified, from a club not in the game, and not playing or officiating elsewhere in the slot...
    let officials = GameOfficial::query().get().await?;
    assert!(!officials.is_empty());
    let club_of: HashMap<i64, i64> = ClubUser::query()
        .get()
        .await?
        .iter()
        .map(|member| (member.user_id, member.club_id))
        .collect();
    let team_club: HashMap<i64, i64> = Team::query()
        .get()
        .await?
        .iter()
        .map(|team| (team.id, team.club_id))
        .collect();

    for official in &officials {
        let game = games
            .iter()
            .find(|game| game.id == official.game_id)
            .expect("the game exists");
        let slot: Vec<&Game> = games
            .iter()
            .filter(|other| other.event_id == game.event_id && other.start_time == game.start_time)
            .collect();

        assert!(![team_club[&game.team_a_id], team_club[&game.team_b_id]].contains(&club_of[&official.user_id]));

        if let Some(test) = Position::find(official.position).and_then(|position| position.test) {
            let passed = UserRefereeTest::query()
                .filter(UserRefereeTest::user_id.eq(official.user_id) & UserRefereeTest::referee_test_id.eq(test))
                .exists()
                .await?;
            assert!(passed);
        }

        let playing: Vec<i64> = slot
            .iter()
            .flat_map(|other| [other.team_a_id, other.team_b_id])
            .collect();
        let rostered = EventRoster::query()
            .filter(
                EventRoster::event_id.eq(game.event_id)
                    & EventRoster::user_id.eq(official.user_id)
                    & EventRoster::team_id.is_in(&playing),
            )
            .exists()
            .await?;
        assert!(!rostered);

        let slot_ids: Vec<i64> = slot.iter().map(|other| other.id).collect();
        let booked = officials
            .iter()
            .filter(|other| other.user_id == official.user_id && slot_ids.contains(&other.game_id))
            .count();
        assert_eq!(booked, 1);
    }

    // Rostered players belong to the club whose team they're on...
    let strays = db::query!(
        "SELECT COUNT(*) FROM event_rosters
        JOIN teams ON teams.id = event_rosters.team_id
        LEFT JOIN club_user ON club_user.user_id = event_rosters.user_id AND club_user.club_id = teams.club_id
        WHERE club_user.id IS NULL"
    )
    .select_one_as::<i64>()
    .await?;
    assert_eq!(strays, Some(0));

    Ok(())
}
