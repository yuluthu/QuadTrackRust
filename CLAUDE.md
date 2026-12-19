# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

@AGENTS.md

## What this is

QuadTrack: a quadball tournament tracker (clubs, teams, events, rosters, fixtures, live game clocks and scores, officials). It ports the PHP app at `F:\Code\Laravel2` (Laravel 12 + Inertia React) to Laravel for Rust. Laravel2 is the reference for behaviour and user-facing messages. Two-factor auth was deliberately dropped; don't re-add it.

The framework skills that AGENTS.md lists are in `skills/`, not `.agents/skills/`.

## Commands

- Full dev stack: `npm run dev` runs the Rust server, queue worker, Vite and Reverb together, each restarting on change.
- Single Rust test file: `cargo test --test game_events`. Single test: `cargo test --test game_events each_team_gets`.
- Frontend unit tests (`resources/js/**/*.test.ts`): `npm test`.
- CI (`.github/workflows/ci.yml`) runs `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, `npm run types:check`, `npm run check` and `npm run build`. Warnings fail the build. rustfmt uses `max_width = 120`.
- Rust tests need a running MariaDB from `.env` (or `.env.testing`). `src/testing.rs` refreshes the database and overrides env for tests: sync queue, discarded broadcasts, memory session/cache, 4 bcrypt rounds.

## Architecture

**Pages are thin shells; the data comes from `/api`.** Most web routes render an Inertia page with only an id as a prop (e.g. `events::show` → `props! { eventId }`). Some use `route.inertia(...)` with no handler at all. The React page then loads and changes its data through JSON endpoints under `/api/*` using `api()` in `resources/js/api/client.ts`. Those endpoints sit in the **web** middleware group (`src/routes/web.rs`), not a stateless API group, because they use the session cookie and XSRF token. Reads are public and writes are behind `Authenticate`. Handlers for these endpoints live in `src/http/handlers/api/`. The top-level `src/http/handlers/` has the Inertia and auth handlers.

**Authorization is role rows, not policies.** `user_roles` rows hold a `role_id` scoped by `club_id`/`event_id`; both null means global. `Role` (site admin, event admin, club admin) and `RefereeTest` constants in `src/models/user.rs` must match the rows their migrations insert. Checks go through `User::is_admin`, `can_manage_events(event)` and `can_manage_club(club)`, or through the `Option<&User>` wrappers in `src/http/handlers/api/mod.rs`. These checks use raw `db::query!` SQL with MariaDB's `<=>`. The database is MariaDB/MySQL only (`database-mysql` feature).

**Queries live on the models.** Handlers call functions such as `EventTeam::signed_up(event)` or `User::names()` and hold no `db::query!` themselves. Look for an existing function before adding one. Use the typed query builder for one table, and `db::query!` inside the model function for joins, which model queries can't select from.

**Deleted users, teams, roster places and roles are hidden, not removed.** Their rows stay as a record with `deleted_at` set (`users`, `teams`, `event_rosters`, `user_roles`). The framework has no soft deletes, so every query on these tables must filter `deleted_at IS NULL` itself (a user joined from a visible role or roster row is already visible; a team joined from an event or game is left in, so played games keep its name), and nothing may call `.delete()` on them. Nobody can delete their own account or remove their own admin roles; site admins delete users at `DELETE /api/admin/users/{user}` and restore all four from the Admin page's Deleted tab. Deleting a team takes it out of events that aren't over (sign-up, roster places, unplayed fixtures) and leaves finished events and played games alone; restoring it doesn't sign it up again.

**Live updates.** `GameUpdated` (`src/events/mod.rs`) broadcasts a game's clock and score straight to Reverb. It goes out on the public channels `events.{id}` and `board`; `src/routes/channels.rs` is empty on purpose because these channels need no authorization. Call `GameUpdated::send`/`send_to_others` **after** the change is committed. `send_to_others` relies on the `X-Socket-ID` header that `api()` adds, so the tab that made the change is skipped. If the broadcast fails, the error is reported and the request still succeeds.

**Game state is derived, not stored.**
- Clock: `games.clock_elapsed`, `clock_started_ms` (set while running) and `clock_run_ms`. `support::clock::Clock::of` computes the current value. `MAX_MS` must stay in sync with `maxClockMs` in `resources/js/components/game-clock.tsx`.
- Score: summed from `game_events` that are not `reverted` (goal = 1, flag catch = 3) in `support::scores`. Removing a game event as a mistake sets `reverted` and does not delete the row. `GameEvent` type ids are constants on the model.
- Officials positions and their slot counts are the constant table `Position::ALL` in `src/models/game.rs`, not database rows.
- Timekeeping: each game gets a 6-character `timekeeper_code` (model `creating` hook). A signed-in user claims the game by entering the code: one conditional UPDATE, throttled to 5 tries a minute. A timekeeper who isn't an admin loses edit rights 2 hours after the clock first starts (`can_timekeep` in `api/games.rs`).

**Time.** Fixtures are UK wall-clock `civil::DateTime`. Use `support::venue` (`Europe/London`) for "now"/"today" comparisons, not UTC.

**Other cross-cutting pieces.**
- Logos are stored on the `public` disk through `support::logo`.
- The `appearance`, `font`, `text_size` and `sidebar_state` cookies are left unencrypted because the browser sets them. The `handle_appearance` middleware shares them with the root view.
- `HandleInertiaRequests` adds `auth.user.is_admin` to the shared props.
- Migrations are Rust files in `database/migrations/`, compiled in by `migrations!`; `build.rs` reruns the build when they change.
- The default seeder (`database/seeders/`) creates `test@example.com` / `password` plus demo data.
- `/tournaments/*` permanently redirects to `/events/*` so old links keep working.

## Deployment

Pushes to `main` (production) or `dev` run CI, then `.github/workflows/deploy.yml` builds the binary and assets and activates them on the server over SSH. `deploy/README.md` covers server setup, ports and the Apache proxy.
