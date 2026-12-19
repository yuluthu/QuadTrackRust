import { describe, expect, it } from 'vite-plus/test';
import { clockMs, formatClock, maxClockMs, newestClock, runMs } from './game-clock';

const running = { elapsed: 60_000, running: true, run: 50_000 };
const paused = { ...running, running: false };

describe('clockMs', () => {
    it('counts on from when the state arrived, only while running', () => {
        expect(clockMs(running, 1_000, 6_000)).toBe(65_000);
        expect(clockMs(paused, 1_000, 6_000)).toBe(60_000);
    });

    it('never runs backwards if the device clock does', () => {
        expect(clockMs(running, 6_000, 1_000)).toBe(60_000);
    });

    it('stops at the same limit as the server', () => {
        // MAX_MS in src/support/clock.rs, which has a matching test.
        expect(maxClockMs).toBe(7_259_000);
        expect(clockMs({ ...running, elapsed: maxClockMs - 1 }, 0, 10_000)).toBe(maxClockMs);
    });
});

describe('runMs', () => {
    it('counts run time apart from the clock', () => {
        expect(runMs(running, 1_000, 6_000)).toBe(55_000);
        expect(runMs(paused, 1_000, 6_000)).toBe(50_000);
        expect(runMs(running, 6_000, 1_000)).toBe(50_000);
    });
});

describe('newestClock', () => {
    const live = { clock: paused, since: 2_000, started: true };

    it('takes a live update only when it is newer than the page load', () => {
        expect(newestClock(running, false, 1_000, live)).toBe(live);
        expect(newestClock(running, false, 3_000, live)).toEqual({ clock: running, started: false, since: 3_000 });
        expect(newestClock(running, false, 3_000, undefined).clock).toBe(running);
    });
});

describe('formatClock', () => {
    it('shows minutes past the hour and whole seconds', () => {
        expect(formatClock(0)).toBe('0:00');
        expect(formatClock(65_999)).toBe('1:05');
        expect(formatClock(maxClockMs)).toBe('120:59');
    });
});
