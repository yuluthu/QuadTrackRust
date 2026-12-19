import { useState } from 'react';
import type { ReactNode } from 'react';

type SearchablePerson = { id: number; name: string };

/**
 * A search box that lists matching people, each with an action button.
 * Nothing is listed until something is typed; people keep the order they are given in,
 * so pass the likeliest first. Uses the page's --tl-* theme colours.
 */
export function UserSearch<T extends SearchablePerson>({
    people,
    onPick,
    searchText = (person) => [person.name],
    renderPerson = (person) => person.name,
    actionLabel = 'Add',
    actionAriaLabel,
    confirmPick = () => null,
    disabled = false,
    placeholder = 'Search people',
    ariaLabel = 'Search people',
    limit = 8,
}: {
    people: T[];
    onPick: (person: T) => void;
    /** Text a search can match; defaults to the name. */
    searchText?: (person: T) => (string | null | undefined)[];
    /** How each result is shown; defaults to the name. */
    renderPerson?: (person: T) => ReactNode;
    actionLabel?: string;
    actionAriaLabel?: (person: T) => string;
    /** A message to confirm before picking this person, or null to pick straight away. */
    confirmPick?: (person: T) => string | null;
    disabled?: boolean;
    placeholder?: string;
    ariaLabel?: string;
    limit?: number;
}) {
    const [query, setQuery] = useState('');
    const [confirming, setConfirming] = useState<number | null>(null);
    const needle = query.trim().toLowerCase();
    const matches =
        needle === ''
            ? []
            : people
                  .filter((person) => searchText(person).some((text) => text?.toLowerCase().includes(needle)))
                  .slice(0, limit);

    return (
        <div>
            <input
                type="search"
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                placeholder={placeholder}
                aria-label={ariaLabel}
                className="h-10 w-full rounded-xl border border-ink/15 bg-[var(--tl-highlight)] px-3 text-sm text-[var(--tl-text)] outline-none focus:border-[var(--tl-primary)]"
            />
            {matches.length === 0 ? (
                <p className="mt-3 text-sm text-[var(--tl-faded)]">
                    {needle === '' ? 'Type a name to find someone.' : 'No one matches that search.'}
                </p>
            ) : (
                <ul className="mt-2 divide-y divide-ink/10">
                    {matches.map((person) => {
                        const warning = confirmPick(person);

                        return (
                            <li key={person.id} className="py-2">
                                <div className="flex items-center justify-between gap-3">
                                    <div className="min-w-0">{renderPerson(person)}</div>
                                    <button
                                        type="button"
                                        disabled={disabled}
                                        onClick={() => (warning === null ? onPick(person) : setConfirming(person.id))}
                                        aria-label={actionAriaLabel?.(person)}
                                        aria-expanded={warning === null ? undefined : confirming === person.id}
                                        className="h-9 shrink-0 rounded-full bg-[var(--tl-primary)] px-4 text-sm font-semibold text-[var(--tl-on-primary)] hover:bg-[var(--tl-primary-hover)] disabled:opacity-50"
                                    >
                                        {actionLabel}
                                    </button>
                                </div>
                                {warning !== null && confirming === person.id && (
                                    <div
                                        role="alert"
                                        className="mt-2 rounded-xl border border-yellow-300/40 px-4 py-3 text-sm"
                                    >
                                        <p className="text-yellow-100">{warning}</p>
                                        <div className="mt-3 flex gap-2">
                                            <button
                                                type="button"
                                                disabled={disabled}
                                                onClick={() => {
                                                    setConfirming(null);
                                                    onPick(person);
                                                }}
                                                className="h-9 rounded-full bg-[var(--tl-primary)] px-4 font-semibold text-[var(--tl-on-primary)] hover:bg-[var(--tl-primary-hover)] disabled:opacity-50"
                                            >
                                                {actionLabel} anyway
                                            </button>
                                            <button
                                                type="button"
                                                onClick={() => setConfirming(null)}
                                                className="h-9 rounded-full border border-ink/15 px-4 text-[var(--tl-faded)] hover:text-ink"
                                            >
                                                Cancel
                                            </button>
                                        </div>
                                    </div>
                                )}
                            </li>
                        );
                    })}
                </ul>
            )}
        </div>
    );
}
