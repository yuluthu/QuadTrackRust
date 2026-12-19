import { describe, expect, it } from 'vite-plus/test';
import { cancelledCards, runningTimeout } from './card-timers';
import type { TimedEvent } from './card-timers';

const home = 1;
const away = 2;
let nextId = 1;

// Times are run seconds: how long the clock had actually run.
function card(
    colour: 'yellow' | 'red' | 'blue',
    team: number,
    at: number,
    releasedAt: number | null = null,
): TimedEvent {
    return {
        id: nextId++,
        type: 'card',
        card: colour,
        team_id: team,
        run_second: at,
        released_second: releasedAt,
    };
}

function goal(team: number, at: number): TimedEvent {
    return {
        id: nextId++,
        type: 'goal',
        card: null,
        team_id: team,
        run_second: at,
        released_second: null,
    };
}

const scores = (event: TimedEvent) => event.type === 'goal';

describe('cancelledCards', () => {
    it('ends blue before yellow before red, earliest first within a colour', () => {
        const red = card('red', home, 300);
        const yellowFirst = card('yellow', home, 305);
        const yellowSecond = card('yellow', home, 310);
        const blue = card('blue', home, 315);
        const events = [red, yellowFirst, yellowSecond, blue, goal(away, 320), goal(away, 325), goal(away, 330)];

        // Each card with the run second of the score that ended it.
        expect([...cancelledCards(events, scores)]).toEqual([
            [blue.id, 320],
            [yellowFirst.id, 325],
            [yellowSecond.id, 330],
        ]);
    });

    it("leaves the scoring team's own cards running", () => {
        const events = [card('yellow', home, 300), goal(home, 310)];

        expect(cancelledCards(events, scores).size).toBe(0);
    });

    it('ignores cards whose minute has already run out', () => {
        const events = [card('yellow', home, 300), goal(away, 360)];

        expect(cancelledCards(events, scores).size).toBe(0);
    });

    it('skips a card released by hand and ends the next one instead', () => {
        const blue = card('blue', home, 300, 310);
        const yellow = card('yellow', home, 305);
        const events = [blue, yellow, goal(away, 320)];

        expect([...cancelledCards(events, scores).keys()]).toEqual([yellow.id]);
    });

    it('brings a card back when the goal that ended it is removed', () => {
        const yellow = card('yellow', home, 300);
        const scored = goal(away, 320);

        expect(cancelledCards([yellow, scored], scores).has(yellow.id)).toBe(true);
        // A removed goal is no longer in the events the server sends.
        expect(cancelledCards([yellow], scores).has(yellow.id)).toBe(false);
    });

    it('goes by run time, not the order events arrive in', () => {
        // Entered late, but the goal came first in run time, before the card was given.
        const yellow = card('yellow', home, 330);
        const events = [yellow, goal(away, 320)];

        expect(cancelledCards(events, scores).size).toBe(0);
    });
});

describe('runningTimeout', () => {
    const at = (iso: string) => ({ type: 'timeout', recorded_at: iso });
    const start = Date.parse('2026-12-07T10:00:00Z');

    it('counts a minute down from when the timeout was recorded', () => {
        const events = [at('2026-12-07T10:00:00Z')];

        expect(runningTimeout(events, start)?.left).toBe(60);
        expect(runningTimeout(events, start + 50_500)?.left).toBe(10);
        expect(runningTimeout(events, start + 59_999)?.left).toBe(1);
        expect(runningTimeout(events, start + 60_000)).toBeNull();
    });

    it('ignores other events and timeouts that have ended', () => {
        const events = [{ type: 'goal', recorded_at: '2026-12-07T10:00:30Z' }, at('2026-12-07T09:58:00Z')];

        expect(runningTimeout(events, start)).toBeNull();
    });
});
