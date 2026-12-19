import { useEffect, useState } from 'react';
import { api, ApiError } from '@/api/client';

type Hidden = { id: number; name: string; deleted_at: string };

type DeletedTeam = Hidden & { club_name: string | null };

type DeletedUser = Hidden & { club_name: string | null };

type DeletedPlace = Hidden & {
    team_name: string | null;
    event_name: string | null;
    shirt_number: number | null;
};

/** `scope` is the club or event the role was for; null means everywhere. */
type DeletedRole = Hidden & { role: string; scope: string | null };

type Deleted = { users: DeletedUser[]; teams: DeletedTeam[]; rosters: DeletedPlace[]; roles: DeletedRole[] };

function formatTime(value: string): string {
    return new Date(value).toLocaleString('en-GB', { dateStyle: 'medium', timeStyle: 'short' });
}

/** Users, teams, roster places and roles that were removed, for a site admin to put back. */
export function DeletedRecords({ onRestored }: { onRestored: () => Promise<unknown> }) {
    const [deleted, setDeleted] = useState<Deleted | null>(null);
    const [loadFailed, setLoadFailed] = useState(false);
    // The restore address of the row being saved, and any error by the same key.
    const [saving, setSaving] = useState<string | null>(null);
    const [errors, setErrors] = useState<Record<string, string>>({});

    function load() {
        return api<Deleted>('/api/admin/deleted').then(setDeleted);
    }

    useEffect(() => {
        load().catch(() => setLoadFailed(true));
    }, []);

    async function restore(url: string) {
        setSaving(url);
        setErrors({});

        try {
            await api(url, { method: 'POST' });
            await Promise.all([load(), onRestored()]);
        } catch (error) {
            setErrors({
                [url]:
                    error instanceof ApiError
                        ? (Object.values(error.errors)[0] ?? 'Could not restore that.')
                        : 'Could not restore that.',
            });
        } finally {
            setSaving(null);
        }
    }

    if (deleted === null) {
        return (
            <p className="mt-6 text-sm text-[var(--tl-faded)]">
                {loadFailed ? 'Could not load deleted records.' : 'Loading…'}
            </p>
        );
    }

    function section<T extends Hidden>(
        title: string,
        empty: string,
        kind: 'users' | 'teams' | 'rosters' | 'roles',
        rows: T[],
        details: (row: T) => (string | null | false)[],
    ) {
        return (
            <section className="mt-6 rounded-3xl border border-ink/10 bg-[var(--tl-secondary)] p-5">
                <h2 className="text-sm font-medium tracking-wide text-[var(--tl-primary)] uppercase">{title}</h2>
                {rows.length === 0 ? (
                    <p className="mt-4 text-sm text-[var(--tl-faded)]">{empty}</p>
                ) : (
                    <ul className="mt-4 divide-y divide-ink/10">
                        {rows.map((row) => {
                            const url = `/api/admin/${kind}/${row.id}/restore`;
                            const about = details(row).filter(Boolean).join(' · ');

                            return (
                                <li key={row.id} className="py-3">
                                    <div className="flex items-center justify-between gap-3">
                                        <div className="min-w-0">
                                            <p>{row.name}</p>
                                            <p className="text-sm text-[var(--tl-faded)]">
                                                {about} · Removed {formatTime(row.deleted_at)}
                                            </p>
                                        </div>
                                        <button
                                            type="button"
                                            disabled={saving !== null}
                                            onClick={() => restore(url)}
                                            aria-label={`Restore ${row.name}, ${about}`}
                                            className="h-9 shrink-0 rounded-full border border-ink/15 px-4 text-sm text-[var(--tl-faded)] hover:text-ink disabled:opacity-50"
                                        >
                                            Restore
                                        </button>
                                    </div>
                                    {errors[url] && (
                                        <p role="alert" className="mt-2 text-sm text-red-200">
                                            {errors[url]}
                                        </p>
                                    )}
                                </li>
                            );
                        })}
                    </ul>
                )}
            </section>
        );
    }

    return (
        <>
            {section('Deleted users', 'No deleted users.', 'users', deleted.users, (user) => [
                user.club_name ?? 'No club',
            ])}
            {section('Deleted teams', 'No deleted teams.', 'teams', deleted.teams, (team) => [
                team.club_name ?? 'No club',
            ])}
            {section('Removed roster places', 'No removed roster places.', 'rosters', deleted.rosters, (place) => [
                place.team_name ?? 'Deleted team',
                place.event_name,
                place.shirt_number !== null && `Number ${place.shirt_number}`,
            ])}
            {section('Removed roles', 'No removed roles.', 'roles', deleted.roles, (role) => [
                role.role,
                role.scope ?? 'Everywhere',
            ])}
        </>
    );
}
