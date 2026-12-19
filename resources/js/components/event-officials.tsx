import { useEffect, useState } from 'react';
import { api } from '@/api/client';

type RefereeTest = { id: number; name: string };

export type Person = {
    id: number;
    name: string;
    /** Their team at this event, if they're on a roster. */
    team: string | null;
    /** Searched but not shown. */
    club: string | null;
    tests: number[];
    /** Games they're scheduled to officiate at this event. */
    scheduled: number;
};

/** A column to sort by; a number is a referee test's id. */
type SortColumn = 'name' | 'team' | 'scheduled' | number;

type Sort = { column: SortColumn; direction: 1 | -1 };

/** Sorted by the column, then by name. No team sorts first, and passing a test before not. */
export function sortOfficials<T extends Person>(people: T[], sort: Sort): T[] {
    const value = (person: T): string | number =>
        sort.column === 'name'
            ? person.name
            : sort.column === 'team'
              ? (person.team ?? '')
              : sort.column === 'scheduled'
                ? person.scheduled
                : person.tests.includes(sort.column)
                  ? 0
                  : 1;

    return people.slice().sort((a, b) => {
        const [x, y] = [value(a), value(b)];
        const order = typeof x === 'string' ? x.localeCompare(y as string) : x - (y as number);

        return sort.direction * order || a.name.localeCompare(b.name);
    });
}

const fieldClass =
    'h-10 rounded-xl border border-ink/15 bg-[var(--tl-highlight)] px-3 text-sm text-[var(--tl-text)] outline-none focus:border-[var(--tl-primary)]';

/** Everyone who could officiate at an event, searchable and filterable, for its admins to plan with. */
export function EventOfficials({ eventId }: { eventId: number }) {
    const [data, setData] = useState<{
        tests: RefereeTest[];
        people: Person[];
    } | null>(null);
    const [query, setQuery] = useState('');
    // Show only people who have passed every ticked test.
    const [needed, setNeeded] = useState<number[]>([]);
    const [notPlaying, setNotPlaying] = useState(false);
    const [notScheduled, setNotScheduled] = useState(false);
    const [sort, setSort] = useState<Sort>({ column: 'name', direction: 1 });

    useEffect(() => {
        void api<{ tests: RefereeTest[]; people: Person[] }>(`/api/events/${eventId}/officials`).then(setData);
    }, [eventId]);

    if (data === null) {
        return null;
    }

    const needle = query.trim().toLowerCase();
    const shown = sortOfficials(
        data.people.filter(
            (person) =>
                (needle === '' ||
                    [person.name, person.team, person.club].some((text) => text?.toLowerCase().includes(needle))) &&
                needed.every((test) => person.tests.includes(test)) &&
                (!notPlaying || person.team === null) &&
                (!notScheduled || person.scheduled === 0),
        ),
        sort,
    );

    // A new column sorts ascending; the same one again flips it.
    function sortBy(column: SortColumn) {
        setSort((current) => ({
            column,
            direction: current.column === column ? (-current.direction as 1 | -1) : 1,
        }));
    }

    function toggleTest(test: number) {
        setNeeded((current) => (current.includes(test) ? current.filter((id) => id !== test) : [...current, test]));
    }

    return (
        <section className="mt-6 rounded-3xl border border-ink/10 bg-[var(--tl-secondary)] p-5">
            <h2 className="text-sm font-medium tracking-wide text-[var(--tl-primary)] uppercase">
                Available officials
            </h2>
            <div className="mt-4 flex flex-col gap-3">
                <input
                    type="search"
                    value={query}
                    onChange={(e) => setQuery(e.target.value)}
                    placeholder="Search by name, team or club"
                    aria-label="Search officials by name, team or club"
                    className={`${fieldClass} w-full`}
                />
                <fieldset className="flex flex-wrap items-center gap-x-5 gap-y-2 text-sm">
                    <legend className="sr-only">Filters</legend>
                    {data.tests.map((test) => (
                        <label key={test.id} className="flex items-center gap-2">
                            <input
                                type="checkbox"
                                checked={needed.includes(test.id)}
                                onChange={() => toggleTest(test.id)}
                                className="size-4 accent-[var(--tl-primary)]"
                            />
                            Passed {test.name.toLowerCase()}
                        </label>
                    ))}
                    <label className="flex items-center gap-2">
                        <input
                            type="checkbox"
                            checked={notPlaying}
                            onChange={(e) => setNotPlaying(e.target.checked)}
                            className="size-4 accent-[var(--tl-primary)]"
                        />
                        Not playing at this event
                    </label>
                    <label className="flex items-center gap-2">
                        <input
                            type="checkbox"
                            checked={notScheduled}
                            onChange={(e) => setNotScheduled(e.target.checked)}
                            className="size-4 accent-[var(--tl-primary)]"
                        />
                        Not scheduled yet
                    </label>
                </fieldset>
                <p className="text-sm text-[var(--tl-faded)]" aria-live="polite">
                    Showing {shown.length} of {data.people.length}
                </p>
            </div>
            <div className="mt-3 overflow-x-auto">
                <table className="w-full text-left text-sm">
                    <thead className="text-[var(--tl-faded)]">
                        <tr className="border-b border-ink/10">
                            <SortHeader label="Name" column="name" sort={sort} onSort={sortBy} className="py-2 pr-4" />
                            <SortHeader
                                label="Team at this event"
                                column="team"
                                sort={sort}
                                onSort={sortBy}
                                className="py-2 pr-4"
                            />
                            {data.tests.map((test) => (
                                <SortHeader
                                    key={test.id}
                                    label={test.name}
                                    column={test.id}
                                    sort={sort}
                                    onSort={sortBy}
                                    className="py-2 pr-4 text-center"
                                />
                            ))}
                            <SortHeader
                                label="Games scheduled"
                                column="scheduled"
                                sort={sort}
                                onSort={sortBy}
                                className="py-2 text-right"
                            />
                        </tr>
                    </thead>
                    <tbody className="divide-y divide-ink/10">
                        {shown.map((person) => (
                            <tr key={person.id}>
                                <td className="py-2 pr-4">{person.name}</td>
                                <td className="py-2 pr-4 text-[var(--tl-faded)]">{person.team ?? '–'}</td>
                                {data.tests.map((test) => (
                                    <td key={test.id} className="py-2 pr-4 text-center">
                                        {person.tests.includes(test.id) ? (
                                            <span className="text-[var(--tl-primary)]">
                                                ✓<span className="sr-only">Passed</span>
                                            </span>
                                        ) : (
                                            <span className="sr-only">Not passed</span>
                                        )}
                                    </td>
                                ))}
                                <td className="py-2 text-right tabular-nums">{person.scheduled}</td>
                            </tr>
                        ))}
                    </tbody>
                </table>
                {shown.length === 0 && (
                    <p className="mt-3 text-sm text-[var(--tl-faded)]">No one matches those filters.</p>
                )}
            </div>
        </section>
    );
}

function SortHeader({
    label,
    column,
    sort,
    onSort,
    className,
}: {
    label: string;
    column: SortColumn;
    sort: Sort;
    onSort: (column: SortColumn) => void;
    className: string;
}) {
    const active = sort.column === column;

    return (
        <th
            scope="col"
            aria-sort={active ? (sort.direction === 1 ? 'ascending' : 'descending') : 'none'}
            className={`font-medium ${className}`}
        >
            <button
                type="button"
                onClick={() => onSort(column)}
                className={`inline-flex items-center gap-1 hover:text-ink ${active ? 'text-[var(--tl-text)]' : ''}`}
            >
                {label}
                <span aria-hidden className="w-3">
                    {active ? (sort.direction === 1 ? '▲' : '▼') : ''}
                </span>
            </button>
        </th>
    );
}
