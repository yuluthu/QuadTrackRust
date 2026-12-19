import { Link } from '@inertiajs/react';
import { echo } from '@laravel/echo-react';
import type { ConnectionStatus } from 'laravel-echo';
import { useEffect, useState, useSyncExternalStore } from 'react';
import Query from '@/api/Query';
import { GameClock, newestClock, useLiveGames } from '@/components/game-clock';
import type { GameClockState } from '@/components/game-clock';
import { flagMark } from '@/lib/flag-catch';

export type BoardTeam = {
    id: number;
    name: string;
    logo: string | null;
};

export type BoardFixture = {
    game_id: number;
    event_id: number;
    group: string;
    team_a_id: number;
    team_b_id: number;
    team_a_score: number;
    team_b_score: number;
    flag_catch_team_id: number | null;
    when: string;
    pitch: number;
    live: boolean;
    // Null until the game clock has been started.
    clock: GameClockState | null;
    // On the user's own board: what they do in the game, e.g. "Playing for Harriers" or "Head referee".
    role: string | null;
};

export type BoardData = {
    // The events the fixtures belong to, in the order their first game comes up.
    events: { id: number; name: string }[];
    polled_at: string;
    teams: BoardTeam[];
    fixtures: BoardFixture[];
};

type BoardProps = {
    initial?: BoardData | null;
    logos?: boolean;
    roster?: boolean;
    className?: string;
};

export default function Board({ initial = null, logos = false, roster = false, className = '' }: BoardProps) {
    const { board, loadedAt, failed } = useBoardState(initial, roster);
    const connection = useConnection();
    // Every event's games come down one channel, since the board mixes events.
    const liveGames = useLiveGames('board');

    const teams = board?.teams ?? [];
    const fixtures = board?.fixtures ?? [];

    function fixtureRow(fixture: BoardFixture) {
        const live = liveGames[fixture.game_id];
        const shown = newestClock(
            fixture.clock ?? { elapsed: 0, running: false, run: 0 },
            Boolean(fixture.clock),
            loadedAt,
            live,
        );
        // A live update beats the last poll only if it arrived after it.
        const score = live && live.since > loadedAt ? live : fixture;
        const teamA = teamFor(teams, fixture.team_a_id);
        const teamB = teamFor(teams, fixture.team_b_id);
        const clockColour = shown.clock.running ? 'text-[var(--tl-primary)]' : 'text-[var(--tl-faded)]';

        return (
            <li
                key={fixture.game_id}
                className="relative grid grid-cols-[1fr_auto_1fr] items-center gap-3 rounded-2xl bg-[var(--tl-bg)] px-4 py-3 hover:bg-ink/5"
            >
                {/* Stretched over the whole tile so any part of it opens the game. */}
                <Link
                    href={`/events/${fixture.event_id}/games/${fixture.game_id}`}
                    aria-label={`${teamA.name} vs ${teamB.name}`}
                    className="absolute inset-0 rounded-2xl"
                />
                <div>
                    {fixture.role ? (
                        <p className="text-xs font-medium text-[var(--tl-primary)]">{fixture.role}</p>
                    ) : (
                        <p className="text-xs text-[var(--tl-dark)]">{fixture.group}</p>
                    )}
                    {logos ? (
                        <p className="mt-2 flex items-center gap-3">
                            <TeamMark team={teamA} />
                            <span className="text-sm text-[var(--tl-dark)]">vs</span>
                            <TeamMark team={teamB} />
                        </p>
                    ) : (
                        <p className="font-medium">
                            {teamA.name}
                            <span className="mx-2 text-[var(--tl-dark)]">vs</span>
                            {teamB.name}
                        </p>
                    )}
                </div>
                {/* Empty cell keeps the score on the right before kick-off. */}
                <div className="text-center">
                    {shown.started && (
                        <GameClock
                            clock={shown.clock}
                            since={shown.since}
                            className={`hidden text-2xl font-semibold tracking-tight @md:inline ${clockColour}`}
                        />
                    )}
                </div>
                <div className="text-right">
                    {/* Narrow tiles: the clock sits above the score, clear of the logos. */}
                    {shown.started && (
                        <GameClock
                            clock={shown.clock}
                            since={shown.since}
                            className={`block text-sm font-semibold @md:hidden ${clockColour}`}
                        />
                    )}
                    <Score fixture={fixture} score={score} />
                    <p className={fixture.live ? 'text-xs text-[var(--tl-primary)]' : 'text-xs text-[var(--tl-dark)]'}>
                        {fixture.when}
                    </p>
                    <p className="text-xs text-[var(--tl-dark)]">Pitch {fixture.pitch}</p>
                </div>
            </li>
        );
    }

    return (
        <div className={className}>
            <section className="rounded-3xl border border-ink/10 bg-[var(--tl-highlight)] p-5 shadow-[0_30px_80px_-40px_rgba(200,162,200,0.45)]">
                <div className="mb-4 flex items-center justify-between gap-3">
                    <h2 className="text-lg font-semibold">Upcoming games</h2>
                    <span className="rounded-full bg-[color-mix(in_srgb,var(--tl-primary)_15%,transparent)] px-3 py-1 text-xs font-medium text-[var(--tl-primary)]">
                        {statusLabel(board, failed, connection)}
                    </span>
                </div>
                <div className="space-y-5">
                    {(board?.events ?? []).map((event) => (
                        <div key={event.id}>
                            <Link
                                href={`/events/${event.id}`}
                                className="mb-2 block text-xs font-medium tracking-wide text-[var(--tl-text)] uppercase hover:text-ink"
                            >
                                {event.name}
                            </Link>
                            <ul className="@container space-y-2">
                                {fixtures.filter((fixture) => fixture.event_id === event.id).map(fixtureRow)}
                            </ul>
                        </div>
                    ))}
                </div>
            </section>
        </div>
    );
}

/**
 * Clocks and scores arrive over the websocket; a reload every minute picks up
 * new fixtures and anything missed while the connection was down.
 */
function useBoardState(
    initial: BoardData | null,
    roster: boolean,
): {
    board: BoardData | null;
    loadedAt: number;
    failed: boolean;
} {
    const [board, setBoard] = useState<BoardData | null>(initial);
    // When the board data arrived; running clocks count on from here.
    const [loadedAt, setLoadedAt] = useState(() => Date.now());
    const [failed, setFailed] = useState(false);

    useEffect(() => {
        const load = () =>
            Query(roster ? 'board?roster=1' : 'board')
                .then((next) => {
                    setBoard(next as BoardData);
                    setLoadedAt(Date.now());
                    setFailed(false);
                })
                .catch(() => setFailed(true));

        // The welcome page already renders with board data from the server.
        if (!initial) {
            void load();
        }

        const timer = window.setInterval(load, 60_000);

        return () => window.clearInterval(timer);
    }, [initial, roster]);

    return { board, loadedAt, failed };
}

/**
 * The websocket's status, or null while server rendering. echo-react's useConnectionStatus
 * opens the socket during render, which crashes Inertia SSR.
 */
function useConnection(): ConnectionStatus | null {
    return useSyncExternalStore(
        (onChange) => echo().connector.onConnectionChange(onChange),
        () => echo().connectionStatus(),
        () => null,
    );
}

function statusLabel(board: BoardData | null, failed: boolean, connection: ConnectionStatus | null): string {
    if (!board) {
        return failed ? 'Offline' : 'Loading';
    }

    if (connection === 'connected') {
        return 'Live';
    }

    if (connection === null || connection === 'connecting') {
        return 'Connecting';
    }

    return connection === 'reconnecting' ? 'Reconnecting' : 'Offline';
}

function teamFor(teams: BoardTeam[], id: number): BoardTeam {
    return (
        teams.find((team) => team.id === id) ?? {
            id,
            name: 'Unknown',
            logo: null,
        }
    );
}

function TeamMark({ team }: { team: BoardTeam }) {
    if (team.logo) {
        return <img src={team.logo} alt={team.name} title={team.name} className="size-12 rounded-xl object-contain" />;
    }

    return (
        <div
            title={team.name}
            aria-label={team.name}
            className="grid size-12 place-items-center rounded-xl bg-ink/10 text-lg font-semibold"
        >
            {team.name.slice(0, 1)}
        </div>
    );
}

type Goal = { side: 'a' | 'b'; n: number };

/** The last goal scored since mount; n changes per goal so the flash replays. */
function useGoal(a: number, b: number): Goal | null {
    const [prev, setPrev] = useState({ a, b });
    const [goal, setGoal] = useState<Goal | null>(null);

    if (a !== prev.a || b !== prev.b) {
        setPrev({ a, b });

        // A lowered score is a correction, not a goal.
        if (a > prev.a || b > prev.b) {
            setGoal({ side: a > prev.a ? 'a' : 'b', n: (goal?.n ?? 0) + 1 });
        }
    }

    return goal;
}

function Score({
    fixture,
    score,
}: {
    fixture: BoardFixture;
    score: Pick<BoardFixture, 'team_a_score' | 'team_b_score' | 'flag_catch_team_id'>;
}) {
    const goal = useGoal(score.team_a_score, score.team_b_score);

    if (score.team_a_score === null || score.team_b_score === null) {
        return <p className="font-semibold tabular-nums">—</p>;
    }

    const flag = score.flag_catch_team_id;
    // Remounting on each goal restarts the animation; once it ends the element looks normal again.
    const flash = (side: 'a' | 'b') => (goal?.side === side ? 'animate-goal-score' : '');

    return (
        <>
            {goal && (
                <span
                    key={goal.n}
                    aria-hidden
                    className="pointer-events-none absolute inset-0 animate-goal rounded-2xl"
                />
            )}
            <p className="font-semibold tabular-nums">
                <span key={`a${goal?.n}`} className={flash('a')}>
                    {score.team_a_score}
                    {flagMark(fixture.team_a_id, flag)}
                </span>
                –
                <span key={`b${goal?.n}`} className={flash('b')}>
                    {score.team_b_score}
                    {flagMark(fixture.team_b_id, flag)}
                </span>
            </p>
        </>
    );
}
