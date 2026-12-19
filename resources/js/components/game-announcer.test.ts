import { describe, expect, it } from 'vite-plus/test';
import { scoreMessage, spokenNames, timeoutMessage } from './game-announcer';

describe('spokenNames', () => {
    const side = (name: string, shorthand_name: string | null = null) => ({
        name,
        shorthand_name,
    });

    it('uses the shorthand, else the initials read letter by letter', () => {
        expect(spokenNames(side('Southampton Quadball Club'), side('Bristol Bears', 'Bears'))).toEqual([
            'S Q C',
            'Bears',
        ]);
        expect(spokenNames(side('university  of bath'), side('Owls'))).toEqual(['U O B', 'O']);
    });

    it('falls back to full names when the two would sound the same', () => {
        expect(spokenNames(side('Owls A', 'Owls'), side('Owls B', 'Owls'))).toEqual(['Owls A', 'Owls B']);
        expect(spokenNames(side('Bath Bears'), side('Bristol Badgers'))).toEqual(['Bath Bears', 'Bristol Badgers']);
    });
});

describe('scoreMessage', () => {
    const score = {
        teamA: 'Owls',
        scoreA: 20,
        teamB: 'Hawks',
        scoreB: 10,
        finished: false,
        flagCaughtBy: null,
    };

    it('says both scores, then the flag catch and the final whistle', () => {
        expect(scoreMessage(score)).toBe('Owls 20, Hawks 10');
        expect(scoreMessage({ ...score, finished: true, flagCaughtBy: 'Hawks' })).toBe(
            'Final score: Owls 20, Hawks 10. Flag caught by Hawks',
        );
    });
});

describe('timeoutMessage', () => {
    it('changes only at the key moments', () => {
        const at = (left: number) => timeoutMessage({ team: 'Owls', left }, false);

        expect(at(60)).toBe('Timeout, Owls. One minute');
        expect(at(31)).toBe(at(60));
        expect(at(30)).toBe('30 seconds left in the timeout');
        expect(at(11)).toBe(at(30));
        expect(at(10)).toBe('10 seconds left in the timeout');
        expect(at(1)).toBe(at(10));
        expect(timeoutMessage(null, false)).toBe('Timeout over');
    });

    it('reminds the timekeeper to tell the head referee', () => {
        expect(timeoutMessage({ team: 'Owls', left: 10 }, true)).toBe(
            'Tell the head referee: 10 seconds left in the timeout',
        );
    });
});
