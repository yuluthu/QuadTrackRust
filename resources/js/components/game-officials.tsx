import { TriangleAlert } from 'lucide-react';
import { useEffect, useState } from 'react';
import { ApiError, api } from '@/api/client';
import { UserSearch } from '@/components/user-search';

type Position = {
    id: number;
    label: string;
    slots: number;
    /** The referee test needed, or null when anyone can fill it. */
    test: number | null;
    test_name: string | null;
};

type Official = {
    position: number;
    slot: number;
    id: number;
    name: string;
    /** Their club, when it has a team in this game: a possible conflict of interest. */
    conflict_club: string | null;
    warnings: string[];
};

type Choice = {
    id: number;
    name: string;
    /** Their team at this event, if they're on a roster. */
    team: string | null;
    /** Searched but not shown. */
    club: string | null;
    /** Their club, when it has a team in this game: a possible conflict of interest. */
    conflict_club: string | null;
    tests: number[];
    officiating_here: boolean;
    warnings: string[];
};

type Officials = {
    canEdit: boolean;
    positions: Position[];
    officials: Official[];
    choices: Choice[];
};

function Warnings({ warnings }: { warnings: string[] }) {
    return warnings.map((warning) => (
        <p key={warning} className="text-sm text-red-300">
            {warning}
        </p>
    ));
}

/** Shown next to someone from a club with a team in the game. */
function ConflictMark({ club }: { club: string }) {
    const label = `Conflict of interest: ${club}`;

    return (
        <span title={label} className="ml-2 inline-flex align-text-bottom text-yellow-300">
            <TriangleAlert aria-hidden className="size-4" />
            <span className="sr-only">{label}</span>
        </span>
    );
}

/** A game's scheduled officials: everyone can see them; the event's admins fill and clear slots. */
export function GameOfficials({ eventId, gameId }: { eventId: number; gameId: number }) {
    const url = `/api/events/${eventId}/games/${gameId}/officials`;
    const [data, setData] = useState<Officials | null>(null);
    const [saving, setSaving] = useState(false);
    // Errors are shown under the position they came from.
    const [errors, setErrors] = useState<Record<number, string>>({});

    function load() {
        return api<Officials>(url).then(setData);
    }

    useEffect(() => {
        void load();
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [url]);

    async function change(position: number, request: Promise<unknown>) {
        setSaving(true);
        setErrors({});

        try {
            await request;
            await load();
        } catch (failure) {
            setErrors({
                [position]:
                    failure instanceof ApiError
                        ? (Object.values(failure.errors)[0] ?? 'Could not save that change.')
                        : 'Could not save that change.',
            });
        } finally {
            setSaving(false);
        }
    }

    if (data === null) {
        return null;
    }

    return (
        <section className="mt-6 rounded-3xl border border-ink/10 bg-[var(--tl-secondary)] p-5">
            <h2 className="text-sm font-medium tracking-wide text-[var(--tl-primary)] uppercase">Officials</h2>
            <div className="mt-4 grid gap-4 md:grid-cols-2">
                {data.positions.map((position) => {
                    const filled = data.officials.filter((official) => official.position === position.id);
                    const slots = Array.from({ length: position.slots }, (_, index) => index + 1);
                    const emptySlot = slots.find((slot) => !filled.some((official) => official.slot === slot));

                    return (
                        <section key={position.id} className="rounded-2xl border border-ink/10 bg-[var(--tl-bg)] p-5">
                            <h3 className="font-semibold">
                                {position.label}
                                {position.slots > 1 && (
                                    <span className="ml-2 text-sm font-normal text-[var(--tl-faded)]">
                                        {filled.length} of {position.slots}
                                    </span>
                                )}
                            </h3>
                            <ul className="mt-3 divide-y divide-ink/10">
                                {slots.map((slot) => {
                                    const official = filled.find((person) => person.slot === slot);

                                    return (
                                        <li key={slot} className="flex items-center justify-between gap-3 py-2">
                                            {official ? (
                                                <div className="min-w-0">
                                                    <p>
                                                        {official.name}
                                                        {official.conflict_club && (
                                                            <ConflictMark club={official.conflict_club} />
                                                        )}
                                                    </p>
                                                    <Warnings warnings={official.warnings} />
                                                </div>
                                            ) : (
                                                <p className="text-sm text-[var(--tl-faded)]">Not scheduled</p>
                                            )}
                                            {official && data.canEdit && (
                                                <button
                                                    type="button"
                                                    disabled={saving}
                                                    onClick={() =>
                                                        change(
                                                            position.id,
                                                            api(`${url}/${position.id}/${slot}`, {
                                                                method: 'DELETE',
                                                            }),
                                                        )
                                                    }
                                                    aria-label={`Remove ${official.name} as ${position.label.toLowerCase()}`}
                                                    className="h-9 shrink-0 rounded-full border border-ink/15 px-4 text-sm text-[var(--tl-faded)] hover:text-ink disabled:opacity-50"
                                                >
                                                    Remove
                                                </button>
                                            )}
                                        </li>
                                    );
                                })}
                            </ul>
                            {data.canEdit && emptySlot !== undefined && (
                                <div className="mt-3">
                                    {/* Choices arrive with people officiating at this event first. */}
                                    <UserSearch
                                        people={data.choices.filter(
                                            (person) => position.test === null || person.tests.includes(position.test),
                                        )}
                                        onPick={(person) =>
                                            change(
                                                position.id,
                                                api(`${url}/${position.id}/${emptySlot}`, {
                                                    method: 'PUT',
                                                    body: {
                                                        user_id: person.id,
                                                    },
                                                }),
                                            )
                                        }
                                        renderPerson={(person) => (
                                            <>
                                                <p>
                                                    {person.name}
                                                    {person.conflict_club && (
                                                        <ConflictMark club={person.conflict_club} />
                                                    )}
                                                    <span className="ml-2 text-sm text-[var(--tl-faded)]">
                                                        {[
                                                            person.team,
                                                            person.officiating_here && 'Officiating at this event',
                                                        ]
                                                            .filter(Boolean)
                                                            .join(' · ')}
                                                    </span>
                                                </p>
                                                <Warnings warnings={person.warnings} />
                                            </>
                                        )}
                                        searchText={(person) => [person.name, person.team, person.club]}
                                        confirmPick={(person) =>
                                            person.conflict_club === null
                                                ? null
                                                : `${person.name} is from ${person.conflict_club}, which has a team in this game, so this may be a conflict of interest.`
                                        }
                                        actionAriaLabel={(person) =>
                                            `Schedule ${person.name} as ${position.label.toLowerCase()}`
                                        }
                                        disabled={saving}
                                        placeholder={`Search for a ${position.label.toLowerCase()}`}
                                        ariaLabel={`Search for a ${position.label.toLowerCase()}`}
                                    />
                                </div>
                            )}
                            {errors[position.id] && <p className="mt-2 text-sm text-red-200">{errors[position.id]}</p>}
                        </section>
                    );
                })}
            </div>
        </section>
    );
}
