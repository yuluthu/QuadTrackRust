import { useEchoPublic } from '@laravel/echo-react';
import { useEffect, useState } from 'react';

/** The clock as the server last reported it. */
export type GameClockState = {
    elapsed: number;
    running: boolean;
    // How long the clock has actually run, in ms; nudging the clock doesn't change it.
    run: number;
};

/** Sent by App\Events\GameUpdated on the events.{id} channel. */
export type GameUpdate = {
    game_id: number;
    started: boolean;
    finished: boolean;
    clock: GameClockState;
    team_a_score: number;
    team_b_score: number;
    flag_catch_team_id: number | null;
};

/** A clock reading and the client time it arrived. */
export type LiveClock = {
    clock: GameClockState;
    since: number;
    started: boolean;
};

/** A live game update and the client time it arrived. */
export type LiveGame = GameUpdate & LiveClock;

/**
 * Listen for game changes and run a callback for each. The channel is
 * `events.{id}` for one event's games, or `board` for every event's.
 */
export function useGameUpdates(channel: string, onUpdate: (update: GameUpdate) => void) {
    useEchoPublic<GameUpdate>(channel, 'GameUpdated', onUpdate, [channel]);
}

/** The latest websocket update for each game on a channel, by game id. */
export function useLiveGames(channel: string): Record<number, LiveGame> {
    const [games, setGames] = useState<Record<number, LiveGame>>({});

    useGameUpdates(channel, (update) =>
        setGames((current) => ({
            ...current,
            [update.game_id]: { ...update, since: Date.now() },
        })),
    );

    return games;
}

/** Whichever is newer: the clock from the last page load, or the last live update. */
export function newestClock(
    loaded: GameClockState,
    started: boolean,
    loadedAt: number,
    live: LiveClock | undefined,
): LiveClock {
    return live && live.since > loadedAt ? live : { clock: loaded, started, since: loadedAt };
}

/** The clock stops at 120:59; keep in sync with GameClock::MAX_MS. */
export const maxClockMs = (121 * 60 - 1) * 1000;

/** Clock time now, given the state and the client time it was received at. */
export function clockMs(clock: GameClockState, since: number, now: number): number {
    return Math.min(maxClockMs, clock.elapsed + (clock.running ? Math.max(0, now - since) : 0));
}

/** Run time now, given the state and the client time it was received at. */
export function runMs(clock: GameClockState, since: number, now: number): number {
    return clock.run + (clock.running ? Math.max(0, now - since) : 0);
}

export function formatClock(ms: number): string {
    const seconds = Math.floor(ms / 1000);

    return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, '0')}`;
}

/** The current time, re-rendering every 250ms while active. */
export function useNow(active: boolean): number {
    const [now, setNow] = useState(() => Date.now());

    useEffect(() => {
        if (!active) {
            return;
        }

        const timer = window.setInterval(() => setNow(Date.now()), 250);

        return () => window.clearInterval(timer);
    }, [active]);

    return now;
}

export function GameClock({ clock, since, className }: { clock: GameClockState; since: number; className?: string }) {
    const now = useNow(clock.running);

    return <span className={`tabular-nums ${className ?? ''}`}>{formatClock(clockMs(clock, since, now))}</span>;
}
