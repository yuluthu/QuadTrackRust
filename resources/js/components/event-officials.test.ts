import { describe, expect, it } from 'vite-plus/test';
import { sortOfficials } from './event-officials';
import type { Person } from './event-officials';

const person = (name: string, team: string | null, tests: number[], scheduled: number): Person => ({
    id: name.length,
    name,
    team,
    club: null,
    tests,
    scheduled,
});

const people = [person('Cara', 'Owls', [1], 2), person('Abe', null, [], 0), person('Ben', 'Bats', [1, 2], 2)];
const names = (list: Person[]) => list.map((p) => p.name);

describe('sortOfficials', () => {
    it('sorts by name either way', () => {
        expect(names(sortOfficials(people, { column: 'name', direction: 1 }))).toEqual(['Abe', 'Ben', 'Cara']);
        expect(names(sortOfficials(people, { column: 'name', direction: -1 }))).toEqual(['Cara', 'Ben', 'Abe']);
    });

    it('puts no team first', () => {
        expect(names(sortOfficials(people, { column: 'team', direction: 1 }))).toEqual(['Abe', 'Ben', 'Cara']);
    });

    it('puts passes first and breaks ties by name', () => {
        expect(names(sortOfficials(people, { column: 1, direction: 1 }))).toEqual(['Ben', 'Cara', 'Abe']);
        expect(names(sortOfficials(people, { column: 'scheduled', direction: -1 }))).toEqual(['Ben', 'Cara', 'Abe']);
    });
});
