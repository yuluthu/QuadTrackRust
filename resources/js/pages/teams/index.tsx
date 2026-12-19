import { Head, useForm } from '@inertiajs/react';
import { useEffect, useState } from 'react';
import type { FormEvent } from 'react';
import { ApiError, api } from '@/api/client';
import { AppHeader } from '@/components/app-header';
import InputError from '@/components/input-error';

type Club = {
    id: number;
    name: string;
};

type Team = {
    id: number;
    name: string;
    shorthand_name: string | null;
    club_id: number;
};

const shorthandHint = "Read out by screen readers in games. Left blank, they read the team's initials.";

const fieldClass =
    'h-10 rounded-xl border border-ink/15 bg-[var(--tl-bg)] px-3 text-sm text-[var(--tl-text)] outline-none focus:border-[var(--tl-primary)]';

export default function TeamsIndex() {
    const [clubs, setClubs] = useState<Club[]>([]);
    const [teams, setTeams] = useState<Team[]>([]);
    const [deleteError, setDeleteError] = useState<string>();
    const [saving, setSaving] = useState(false);
    const add = useForm({
        name: '',
        shorthand_name: '',
        club_id: '',
    });

    function loadTeams() {
        void api<{ clubs: Club[]; teams: Team[] }>('/api/teams').then((data) => {
            setClubs(data.clubs);
            setTeams(data.teams);

            if (data.clubs[0] && add.data.club_id === '') {
                add.setData('club_id', String(data.clubs[0].id));
            }
        });
    }

    useEffect(() => {
        loadTeams();
        // The first load fills the club select once the list arrives.
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, []);

    async function createTeam(event: FormEvent) {
        event.preventDefault();
        add.clearErrors();
        setSaving(true);

        try {
            await api('/api/teams', { method: 'POST', body: add.data });
            add.reset('name', 'shorthand_name');
            loadTeams();
        } catch (error) {
            if (error instanceof ApiError) {
                for (const [field, message] of Object.entries(error.errors)) {
                    add.setError(field as 'name', message);
                }
            }
        } finally {
            setSaving(false);
        }
    }

    const teamsByClub = clubs.map((club) => ({
        club,
        teams: teams.filter((team) => team.club_id === club.id),
    }));

    return (
        <>
            <Head title="Teams" />
            <div className="min-h-screen bg-[var(--tl-bg)] text-[var(--tl-text)]">
                <AppHeader />
                <main className="mx-auto max-w-6xl px-5 py-12">
                    <p className="text-sm tracking-wide text-[var(--tl-primary)] uppercase">Teams</p>
                    <h1 className="mt-2 text-4xl font-semibold tracking-tight">Sides attached to each club.</h1>
                    <p className="mt-3 max-w-xl text-[var(--tl-faded)]">
                        Add a team, move it to another club, or take it off the list.
                    </p>
                    {deleteError && <p className="mt-4 text-sm text-red-300">{deleteError}</p>}

                    <form
                        onSubmit={createTeam}
                        className="mt-10 rounded-3xl border border-ink/10 bg-[var(--tl-highlight)] p-6"
                    >
                        <h2 className="text-lg font-semibold">Add a team</h2>
                        <div className="mt-4 grid gap-3 md:grid-cols-[1fr_10rem_16rem_auto] md:items-start">
                            <div>
                                <input
                                    value={add.data.name}
                                    onChange={(event) => add.setData('name', event.target.value)}
                                    placeholder="Team name"
                                    className={`${fieldClass} w-full`}
                                    required
                                    minLength={5}
                                    maxLength={255}
                                />
                                <InputError message={add.errors.name} className="mt-2" />
                            </div>
                            <div>
                                <input
                                    value={add.data.shorthand_name}
                                    onChange={(event) => add.setData('shorthand_name', event.target.value)}
                                    placeholder="Shorthand"
                                    aria-label="Shorthand name, read out by screen readers in games"
                                    title={shorthandHint}
                                    className={`${fieldClass} w-full`}
                                    maxLength={20}
                                />
                                <InputError message={add.errors.shorthand_name} className="mt-2" />
                            </div>
                            <div>
                                <select
                                    value={add.data.club_id}
                                    onChange={(event) => add.setData('club_id', event.target.value)}
                                    className={`${fieldClass} w-full`}
                                    disabled={clubs.length === 0}
                                >
                                    {clubs.length === 0 && <option value="">No clubs yet</option>}
                                    {clubs.map((club) => (
                                        <option key={club.id} value={club.id}>
                                            {club.name}
                                        </option>
                                    ))}
                                </select>
                                <InputError message={add.errors.club_id} className="mt-2" />
                            </div>
                            <button
                                type="submit"
                                disabled={saving || clubs.length === 0}
                                className="h-10 rounded-full bg-[var(--tl-primary)] px-5 text-sm font-semibold text-[var(--tl-on-primary)] hover:bg-[var(--tl-primary-hover)] disabled:opacity-50"
                            >
                                Add team
                            </button>
                        </div>
                    </form>

                    <div className="mt-8 space-y-6">
                        {teamsByClub.map(({ club, teams: clubTeams }) => (
                            <section
                                key={club.id}
                                className="rounded-3xl border border-ink/10 bg-[var(--tl-secondary)] p-6"
                            >
                                <h2 className="text-xl font-semibold">{club.name}</h2>
                                {clubTeams.length === 0 ? (
                                    <p className="mt-3 text-sm text-[var(--tl-faded)]">No teams attached yet.</p>
                                ) : (
                                    <ul className="mt-4 space-y-3">
                                        {clubTeams.map((team) => (
                                            <TeamRow
                                                key={team.id}
                                                team={team}
                                                clubs={clubs}
                                                onChanged={loadTeams}
                                                onDeleteError={setDeleteError}
                                            />
                                        ))}
                                    </ul>
                                )}
                            </section>
                        ))}
                    </div>
                </main>
            </div>
        </>
    );
}

function TeamRow({
    team,
    clubs,
    onChanged,
    onDeleteError,
}: {
    team: Team;
    clubs: Club[];
    onChanged: () => void;
    onDeleteError: (message: string) => void;
}) {
    const form = useForm({
        name: team.name,
        shorthand_name: team.shorthand_name ?? '',
        club_id: String(team.club_id),
    });
    const [confirming, setConfirming] = useState(false);

    async function save(event: FormEvent) {
        event.preventDefault();
        form.clearErrors();

        try {
            await api(`/api/teams/${team.id}`, {
                method: 'PATCH',
                body: form.data,
            });
            onChanged();
        } catch (error) {
            if (error instanceof ApiError) {
                for (const [field, message] of Object.entries(error.errors)) {
                    form.setError(field as 'name', message);
                }
            }
        }
    }

    async function remove() {
        try {
            await api(`/api/teams/${team.id}`, { method: 'DELETE' });
            onChanged();
        } catch (error) {
            if (error instanceof ApiError) {
                onDeleteError('That team could not be removed.');
            }
        }
    }

    return (
        <li>
            <form
                onSubmit={save}
                className="grid gap-3 rounded-2xl bg-[var(--tl-bg)] p-4 md:grid-cols-[1fr_10rem_16rem_auto]"
            >
                <div>
                    <input
                        value={form.data.name}
                        onChange={(event) => form.setData('name', event.target.value)}
                        className={`${fieldClass} w-full`}
                        required
                        minLength={5}
                        maxLength={255}
                    />
                    <InputError message={form.errors.name} className="mt-2" />
                </div>
                <div>
                    <input
                        value={form.data.shorthand_name}
                        onChange={(event) => form.setData('shorthand_name', event.target.value)}
                        placeholder="Shorthand"
                        aria-label={`Shorthand name for ${team.name}, read out by screen readers in games`}
                        title={shorthandHint}
                        className={`${fieldClass} w-full`}
                        maxLength={20}
                    />
                    <InputError message={form.errors.shorthand_name} className="mt-2" />
                </div>
                <div>
                    <select
                        value={form.data.club_id}
                        onChange={(event) => form.setData('club_id', event.target.value)}
                        className={`${fieldClass} w-full`}
                    >
                        {clubs.map((club) => (
                            <option key={club.id} value={club.id}>
                                {club.name}
                            </option>
                        ))}
                    </select>
                    <InputError message={form.errors.club_id} className="mt-2" />
                </div>
                <div className="flex gap-2">
                    <button
                        type="submit"
                        disabled={form.processing}
                        className="h-10 rounded-full bg-[var(--tl-primary)] px-4 text-sm font-semibold text-[var(--tl-on-primary)] hover:bg-[var(--tl-primary-hover)] disabled:opacity-50"
                    >
                        Save
                    </button>
                    {confirming ? (
                        <button
                            type="button"
                            onClick={remove}
                            className="h-10 rounded-full border border-red-300/40 px-4 text-sm text-red-200"
                        >
                            Confirm
                        </button>
                    ) : (
                        <button
                            type="button"
                            onClick={() => setConfirming(true)}
                            className="h-10 rounded-full border border-ink/15 px-4 text-sm text-[var(--tl-faded)]"
                        >
                            Remove
                        </button>
                    )}
                </div>
            </form>
            {confirming && (
                <p role="alert" className="mt-2 px-4 text-sm text-red-200">
                    This also takes the team out of events that aren&apos;t over, with its roster places and unplayed
                    fixtures there.
                </p>
            )}
        </li>
    );
}
