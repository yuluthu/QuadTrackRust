import { useCallback, useEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { timeoutWarningSeconds } from '@/lib/card-timers';

type Score = {
    teamA: string;
    scoreA: number;
    teamB: string;
    scoreB: number;
    finished: boolean;
    // The team that caught the flag, or null while it's still out.
    flagCaughtBy: string | null;
};

type RunningTimeout = { team: string; left: number };

type Side = { name: string; shorthand_name: string | null };

/**
 * What screen readers call each team: the team's shorthand, or else the team's initials
 * spaced so they're read letter by letter ("S Q C"). Full names if the two would clash.
 */
export function spokenNames(a: Side, b: Side): [string, string] {
    const spoken = (side: Side) =>
        side.shorthand_name ??
        side.name
            .split(/\s+/)
            .filter(Boolean)
            .map((word) => word[0].toUpperCase())
            .join(' ');
    const names: [string, string] = [spoken(a), spoken(b)];

    return names[0] === names[1] ? [a.name, b.name] : names;
}

export function scoreMessage(score: Score): string {
    const flag = score.flagCaughtBy ? `. Flag caught by ${score.flagCaughtBy}` : '';

    return `${score.finished ? 'Final score: ' : ''}${score.teamA} ${score.scoreA}, ${score.teamB} ${score.scoreB}${flag}`;
}

/** Key moments only, not every second. "Timeout over" is also what a cancelled one says. */
export function timeoutMessage(timeout: RunningTimeout | null, timekeeper: boolean): string {
    if (timeout === null) {
        return 'Timeout over';
    }

    if (timeout.left > 30) {
        return `Timeout, ${timeout.team}. One minute`;
    }

    if (timeout.left > timeoutWarningSeconds) {
        return '30 seconds left in the timeout';
    }

    return `${timekeeper ? 'Tell the head referee: ' : ''}${timeoutWarningSeconds} seconds left in the timeout`;
}

/**
 * Hands message to say whenever it changes. null says nothing; undefined means not
 * loaded yet. The first loaded value is skipped: it's what the page opened on.
 */
function useAnnounce(message: string | null | undefined, say: (text: string) => void) {
    const last = useRef<string | null | undefined>(undefined);

    useEffect(() => {
        if (message === undefined) {
            return;
        }

        if (last.current !== undefined && message !== null && message !== last.current) {
            say(message);
        }

        last.current = message;
    }, [message, say]);
}

/**
 * Reads game changes out to screen readers: the score, a timeout's key moments and the
 * timekeeper's release calls. Renders only a hidden live region.
 */
export function GameAnnouncer({
    score,
    timeout,
    timekeeper,
    releaseCall,
}: {
    // null until the game has loaded.
    score: Score | null;
    timeout: RunningTimeout | null;
    timekeeper: boolean;
    releaseCall: string | null;
}) {
    const [announcements, setAnnouncements] = useState<{ id: number; text: string }[]>([]);
    const lastId = useRef(0);
    // Each message is added as a new line, not swapped into the old one: NVDA can miss
    // changed text but reads additions. Lines go after a while so the log stays short.
    // Added a moment late: NVDA drops a line that lands while the rest of the page is still
    // changing (a goal also opens its editor).
    const say = useCallback((text: string) => {
        const id = ++lastId.current;

        window.setTimeout(() => setAnnouncements((current) => [...current, { id, text }]), 100);
        window.setTimeout(() => setAnnouncements((current) => current.filter((item) => item.id !== id)), 7000);
    }, []);

    useAnnounce(score ? scoreMessage(score) : undefined, say);
    useAnnounce(timeoutMessage(timeout, timekeeper), say);
    useAnnounce(releaseCall, say);

    // Always in the page, so screen readers are already listening when lines are added.
    // On <body>, outside the app, like the screen reader libraries put theirs.
    return createPortal(
        <div className="sr-only" role="log" aria-live="polite" aria-relevant="additions">
            {announcements.map((item) => (
                <p key={item.id}>{item.text}</p>
            ))}
        </div>,
        document.body,
    );
}
