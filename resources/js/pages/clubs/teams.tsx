import { Head, Link, useForm, usePage } from '@inertiajs/react';
import { Trash2 } from 'lucide-react';
import { useEffect, useState } from 'react';
import type { FormEvent } from 'react';
import { ApiError, api } from '@/api/client';
import { AppHeader } from '@/components/app-header';
import InputError from '@/components/input-error';
import { Spinner } from '@/components/ui/spinner';
import { clubTypeLabel, clubTypeOptions } from '@/lib/club-types';
import { index as clubs } from '@/routes/clubs';

type Club = {
    id: number;
    name: string;
    logo: string | null;
    club_type: number;
    location: string | null;
    active: boolean;
    admin_ids: number[];
};

type Team = {
    id: number;
    name: string;
    // What screen readers call the team in games; null means its initials.
    shorthand_name: string | null;
    club_id: number;
};

type Person = {
    id: number;
    name: string;
};

const fieldClass =
    'h-10 rounded-xl border border-ink/15 bg-[var(--tl-bg)] px-3 text-sm text-[var(--tl-text)] outline-none focus:border-[var(--tl-primary)]';

const fileClass =
    'block w-full text-sm text-[var(--tl-faded)] file:mr-3 file:h-10 file:rounded-full file:border-0 file:bg-[var(--tl-primary)] file:px-4 file:text-sm file:font-semibold file:text-[var(--tl-on-primary)]';

type ClubPayload = {
    club: Club;
    teams: Team[];
    canEdit: boolean;
    canAssignAdmin: boolean;
    members: Person[];
    users: Person[];
    locations: string[];
};

export default function ClubTeams({ clubId }: { clubId: number }) {
    const [payload, setPayload] = useState<ClubPayload | null>(null);

    function loadClub() {
        return api<ClubPayload>(`/api/clubs/${clubId}`).then(setPayload);
    }

    useEffect(() => {
        void api<ClubPayload>(`/api/clubs/${clubId}`).then(setPayload);
    }, [clubId]);

    if (payload === null) {
        return (
            <>
                <Head title="Club" />
                <div className="min-h-screen bg-[var(--tl-bg)] text-[var(--tl-text)]">
                    <AppHeader />
                </div>
            </>
        );
    }

    return (
        <ClubTeamsEditor
            key={`${payload.club.id}-${payload.club.name}-${payload.club.logo}-${payload.club.club_type}-${payload.club.location}-${payload.club.active}-${payload.club.admin_ids.join('.')}-${payload.teams.map((team) => team.id).join('.')}`}
            club={payload.club}
            teams={payload.teams}
            canEdit={payload.canEdit}
            canAssignAdmin={payload.canAssignAdmin}
            members={payload.members}
            users={payload.users}
            locations={payload.locations}
            onChanged={loadClub}
        />
    );
}

function ClubTeamsEditor({
    club,
    teams,
    canEdit,
    canAssignAdmin,
    members,
    users,
    locations,
    onChanged,
}: {
    club: Club;
    teams: Team[];
    canEdit: boolean;
    canAssignAdmin: boolean;
    members: Person[];
    users: Person[];
    locations: string[];
    onChanged: () => Promise<void>;
}) {
    const [deleteError, setDeleteError] = useState<string>();
    const [teamList, setTeamList] = useState(teams);
    const [teamErrors, setTeamErrors] = useState<Record<number, string>>({});
    const [draftOpen, setDraftOpen] = useState(false);
    const [draftName, setDraftName] = useState('');
    const [draftShorthand, setDraftShorthand] = useState('');
    const [draftError, setDraftError] = useState<string>();
    const [editing, setEditing] = useState(false);
    const [saving, setSaving] = useState(false);
    const [logo, setLogo] = useState<File | null>(null);
    const [logoPreview, setLogoPreview] = useState<string | null>(null);
    const details = useForm({
        name: club.name,
        club_type: String(club.club_type),
        location: club.location ?? '',
        active: club.active ? '1' : '0',
        logo: '',
    });

    useEffect(() => {
        if (!logo) {
            setLogoPreview(null);

            return;
        }

        const preview = URL.createObjectURL(logo);
        setLogoPreview(preview);

        return () => URL.revokeObjectURL(preview);
    }, [logo]);

    function startEdit() {
        details.setData({
            name: club.name,
            club_type: String(club.club_type),
            location: club.location ?? '',
            active: club.active ? '1' : '0',
            logo: '',
        });
        setLogo(null);
        details.clearErrors();
        setTeamList(teams);
        setTeamErrors({});
        setDraftName('');
        setDraftShorthand('');
        setDraftError(undefined);
        setEditing(true);
    }

    function cancelEdit() {
        details.clearErrors();
        setLogo(null);
        setTeamList(teams);
        setTeamErrors({});
        setDraftOpen(false);
        setDraftName('');
        setDraftShorthand('');
        setDraftError(undefined);
        setEditing(false);
    }

    async function saveClub(event: FormEvent) {
        event.preventDefault();
        details.clearErrors();
        setSaving(true);

        try {
            const body = new FormData();
            body.append('name', details.data.name);
            body.append('club_type', details.data.club_type);
            body.append('location', details.data.location);
            body.append('active', details.data.active);

            if (logo) {
                body.append('logo', logo);
            }

            const errors: Record<number, string> = {};
            let teamsSaved = true;

            for (const team of teamList) {
                const original = teams.find((item) => item.id === team.id);

                if (!original || (original.name === team.name && original.shorthand_name === team.shorthand_name)) {
                    continue;
                }

                try {
                    await api(`/api/teams/${team.id}`, {
                        method: 'PATCH',
                        body: {
                            name: team.name,
                            shorthand_name: team.shorthand_name ?? '',
                            club_id: String(team.club_id),
                        },
                    });
                } catch (error) {
                    teamsSaved = false;

                    if (error instanceof ApiError) {
                        errors[team.id] =
                            error.errors.name ?? error.errors.shorthand_name ?? 'That team could not be saved.';
                    }
                }
            }

            setTeamErrors(errors);

            if (draftOpen && teamsSaved) {
                try {
                    const created = await api<Team>('/api/teams', {
                        method: 'POST',
                        body: {
                            name: draftName,
                            shorthand_name: draftShorthand,
                            club_id: String(club.id),
                        },
                    });
                    setTeamList((current) =>
                        [...current, created].sort((left, right) => left.name.localeCompare(right.name)),
                    );
                    setDraftOpen(false);
                    setDraftName('');
                    setDraftShorthand('');
                    setDraftError(undefined);
                } catch (error) {
                    teamsSaved = false;

                    if (error instanceof ApiError) {
                        setDraftError(
                            error.errors.name ??
                                error.errors.shorthand_name ??
                                error.errors.club_id ??
                                'That team could not be saved.',
                        );
                    }
                }
            }

            if (!teamsSaved) {
                return;
            }

            await api(`/api/clubs/${club.id}`, {
                method: 'PATCH',
                body,
            });
            setLogo(null);
            setDraftOpen(false);
            await onChanged();
            setEditing(false);
        } catch (error) {
            if (error instanceof ApiError) {
                for (const [field, message] of Object.entries(error.errors)) {
                    details.setError(field as 'name', message);
                }
            }
        } finally {
            setSaving(false);
        }
    }

    return (
        <>
            <Head title={`${club.name} teams`} />
            <div className="min-h-screen bg-[var(--tl-bg)] text-[var(--tl-text)]">
                <AppHeader />
                <main className="mx-auto max-w-6xl px-5 py-12">
                    <Link href={clubs()} className="text-sm text-[var(--tl-primary)] hover:text-ink">
                        ← All clubs
                    </Link>
                    <h1 className="mt-2 text-4xl font-semibold tracking-tight">{club.name}</h1>
                    {deleteError && <p className="mt-4 text-sm text-red-300">{deleteError}</p>}

                    <section className="mt-10 overflow-hidden rounded-3xl border border-ink/10 bg-[var(--tl-secondary)]">
                        <div className="flex items-center justify-between gap-3 px-6 pt-6">
                            <h2 className="text-lg font-semibold">Club details</h2>
                            {canEdit && !editing && (
                                <button
                                    type="button"
                                    onClick={startEdit}
                                    className="h-10 rounded-full border border-ink/15 px-4 text-sm text-[var(--tl-faded)] hover:text-ink"
                                >
                                    Edit
                                </button>
                            )}
                        </div>
                        {editing ? (
                            <form id="club-details" onSubmit={saveClub}>
                                <div className="mt-4 grid gap-4 px-6">
                                    <div>
                                        <label className="text-sm text-[var(--tl-faded)]">Logo</label>
                                        {(logoPreview || club.logo) && (
                                            <img
                                                src={logoPreview ?? club.logo ?? ''}
                                                alt=""
                                                className="mt-2 size-40 rounded-2xl object-contain"
                                            />
                                        )}
                                        <input
                                            type="file"
                                            accept="image/jpeg,image/png,image/webp,image/gif"
                                            aria-label="Club logo"
                                            onChange={(event) => setLogo(event.target.files?.[0] ?? null)}
                                            className={`${fileClass} mt-2`}
                                        />
                                        <InputError message={details.errors.logo} className="mt-2" />
                                    </div>
                                    <div>
                                        <label className="text-sm text-[var(--tl-faded)]">Name</label>
                                        <input
                                            value={details.data.name}
                                            onChange={(event) => details.setData('name', event.target.value)}
                                            aria-label="Club name"
                                            className={`${fieldClass} mt-1 w-full`}
                                            required
                                            minLength={5}
                                            maxLength={255}
                                        />
                                        <InputError message={details.errors.name} className="mt-2" />
                                    </div>
                                    <div>
                                        <label className="text-sm text-[var(--tl-faded)]">Type</label>
                                        <select
                                            value={details.data.club_type}
                                            onChange={(event) => details.setData('club_type', event.target.value)}
                                            aria-label="Club type"
                                            className={`${fieldClass} mt-1 w-full`}
                                        >
                                            {clubTypeOptions.map((option) => (
                                                <option key={option.value} value={option.value}>
                                                    {option.label}
                                                </option>
                                            ))}
                                        </select>
                                        <InputError message={details.errors.club_type} className="mt-2" />
                                    </div>
                                    <div>
                                        <label className="text-sm text-[var(--tl-faded)]">Location</label>
                                        <select
                                            value={details.data.location}
                                            onChange={(event) => details.setData('location', event.target.value)}
                                            aria-label="Location"
                                            className={`${fieldClass} mt-1 w-full`}
                                            required
                                        >
                                            <option value="">Select a town or city</option>
                                            {locations.map((place) => (
                                                <option key={place} value={place}>
                                                    {place}
                                                </option>
                                            ))}
                                        </select>
                                        <InputError message={details.errors.location} className="mt-2" />
                                    </div>
                                </div>
                            </form>
                        ) : (
                            <div className="mt-6 flex items-start gap-6 px-6">
                                <dl className="grid min-w-0 flex-1 gap-6">
                                    <div>
                                        <dt className="text-sm text-[var(--tl-faded)]">Name</dt>
                                        <dd className="mt-1 text-lg">{club.name}</dd>
                                    </div>
                                    <div>
                                        <dt className="text-sm text-[var(--tl-faded)]">Type</dt>
                                        <dd className="mt-1 text-lg">{clubTypeLabel(club.club_type)}</dd>
                                    </div>
                                    <div>
                                        <dt className="text-sm text-[var(--tl-faded)]">Location</dt>
                                        <dd className="mt-1 text-lg">{club.location ?? 'Not set'}</dd>
                                    </div>
                                </dl>
                                {club.logo && (
                                    <img
                                        src={club.logo}
                                        alt=""
                                        className="size-28 shrink-0 rounded-2xl object-contain sm:size-40"
                                    />
                                )}
                            </div>
                        )}

                        <div className="mt-8 grid gap-4 px-6 pb-6">
                            <section className="rounded-2xl border border-ink/10 bg-[var(--tl-bg)] p-5">
                                <div className="flex items-center justify-between gap-3">
                                    <h3 className="text-sm font-medium tracking-wide text-[var(--tl-primary)] uppercase">
                                        Teams
                                    </h3>
                                    {editing && (
                                        <button
                                            type="button"
                                            onClick={() => {
                                                setDraftName('');
                                                setDraftShorthand('');
                                                setDraftError(undefined);
                                                setDraftOpen(true);
                                            }}
                                            disabled={draftOpen}
                                            className="h-10 rounded-full bg-[var(--tl-primary)] px-5 text-sm font-semibold text-[var(--tl-on-primary)] hover:bg-[var(--tl-primary-hover)] disabled:opacity-50"
                                        >
                                            Add a team
                                        </button>
                                    )}
                                </div>
                                {teamList.length === 0 && !draftOpen ? (
                                    <p className="mt-4 text-sm text-[var(--tl-faded)]">No teams attached yet.</p>
                                ) : editing ? (
                                    <>
                                        <p className="mt-4 text-sm text-[var(--tl-faded)]">
                                            Shorthand name: what screen readers call the team during games. Left blank,
                                            they read the team's initials.
                                        </p>
                                        {/* Headings over the columns; phones stack the boxes and rely on placeholders. */}
                                        <div
                                            aria-hidden="true"
                                            className="mt-4 hidden gap-3 text-xs font-medium tracking-wide text-[var(--tl-faded)] uppercase md:grid md:grid-cols-[1fr_10rem_6rem]"
                                        >
                                            <span>Team name</span>
                                            <span>Shorthand name</span>
                                            <span />
                                        </div>
                                        <ul className="divide-y divide-ink/10">
                                            {teamList.map((team) => (
                                                <TeamRow
                                                    key={team.id}
                                                    team={team}
                                                    error={teamErrors[team.id]}
                                                    onChange={(changes) => {
                                                        setTeamErrors((current) => {
                                                            const next = {
                                                                ...current,
                                                            };
                                                            delete next[team.id];

                                                            return next;
                                                        });
                                                        setTeamList((current) =>
                                                            current.map((item) =>
                                                                item.id === team.id
                                                                    ? {
                                                                          ...item,
                                                                          ...changes,
                                                                      }
                                                                    : item,
                                                            ),
                                                        );
                                                    }}
                                                    onRemoved={() =>
                                                        setTeamList((current) =>
                                                            current.filter((item) => item.id !== team.id),
                                                        )
                                                    }
                                                    onDeleteError={setDeleteError}
                                                />
                                            ))}
                                            {draftOpen && (
                                                <NewTeamRow
                                                    name={draftName}
                                                    shorthand={draftShorthand}
                                                    error={draftError}
                                                    onName={(name) => {
                                                        setDraftError(undefined);
                                                        setDraftName(name);
                                                    }}
                                                    onShorthand={(shorthand) => {
                                                        setDraftError(undefined);
                                                        setDraftShorthand(shorthand);
                                                    }}
                                                    onDone={() => {
                                                        setDraftOpen(false);
                                                        setDraftName('');
                                                        setDraftShorthand('');
                                                        setDraftError(undefined);
                                                    }}
                                                />
                                            )}
                                        </ul>
                                    </>
                                ) : (
                                    <ul className="mt-4 divide-y divide-ink/10">
                                        {teamList.map((team) => (
                                            <li key={team.id} className="py-3">
                                                {team.name}
                                                {team.shorthand_name && (
                                                    <span className="ml-2 text-sm text-[var(--tl-faded)]">
                                                        ({team.shorthand_name})
                                                    </span>
                                                )}
                                            </li>
                                        ))}
                                    </ul>
                                )}
                            </section>

                            <section className="rounded-2xl border border-ink/10 bg-[var(--tl-highlight)] p-5">
                                <h3 className="text-sm font-medium tracking-wide text-[var(--tl-primary)] uppercase">
                                    Associated Players
                                </h3>
                                {canEdit ? (
                                    <ClubMembers
                                        key={users.map((person) => person.id).join('-')}
                                        clubId={club.id}
                                        adminIds={club.admin_ids}
                                        canAssignAdmin={canAssignAdmin}
                                        members={members}
                                        users={users}
                                        onChanged={onChanged}
                                    />
                                ) : members.length === 0 ? (
                                    <p className="mt-4 text-sm text-[var(--tl-faded)]">
                                        No one is associated with this club yet.
                                    </p>
                                ) : (
                                    <ul className="mt-4 divide-y divide-ink/10">
                                        {members.map((member) => (
                                            <li
                                                key={member.id}
                                                className="flex items-center justify-between gap-3 py-3"
                                            >
                                                <span>{member.name}</span>
                                                {club.admin_ids.includes(member.id) && (
                                                    <span className="rounded-full bg-[color-mix(in_srgb,var(--tl-primary)_15%,transparent)] px-3 py-1 text-xs font-medium text-[var(--tl-primary)]">
                                                        Club admin
                                                    </span>
                                                )}
                                            </li>
                                        ))}
                                    </ul>
                                )}
                            </section>
                        </div>

                        {editing && (
                            <div className="flex gap-2 border-t border-ink/10 px-6 py-4">
                                <button
                                    type="submit"
                                    form="club-details"
                                    disabled={saving}
                                    className="inline-flex h-10 items-center gap-2 rounded-full bg-[var(--tl-primary)] px-5 text-sm font-semibold text-[var(--tl-on-primary)] hover:bg-[var(--tl-primary-hover)] disabled:opacity-50"
                                >
                                    {saving && <Spinner />}
                                    Save
                                </button>
                                <button
                                    type="button"
                                    onClick={cancelEdit}
                                    disabled={saving}
                                    className="h-10 rounded-full border border-ink/15 px-4 text-sm text-[var(--tl-faded)] disabled:opacity-50"
                                >
                                    Cancel
                                </button>
                            </div>
                        )}
                    </section>
                </main>
            </div>
        </>
    );
}

function ClubMembers({
    clubId,
    adminIds,
    canAssignAdmin,
    members,
    users,
    onChanged,
}: {
    clubId: number;
    adminIds: number[];
    canAssignAdmin: boolean;
    members: Person[];
    users: Person[];
    onChanged: () => void;
}) {
    // Nobody removes themselves as an admin; the server refuses it too.
    const userId = usePage().props.auth.user?.id;
    const add = useForm({
        user_id: users[0] ? String(users[0].id) : '',
    });

    async function attach(event: FormEvent) {
        event.preventDefault();
        add.clearErrors();

        try {
            await api(`/api/clubs/${clubId}/users`, {
                method: 'POST',
                body: add.data,
            });
            onChanged();
        } catch (error) {
            if (error instanceof ApiError) {
                for (const [field, message] of Object.entries(error.errors)) {
                    add.setError(field as 'user_id', message);
                }
            }
        }
    }

    return (
        <div>
            <form
                onSubmit={attach}
                className="mt-4 flex flex-col gap-3 border-b border-ink/10 pb-4 sm:flex-row sm:items-start"
            >
                <div className="min-w-0 flex-1">
                    <select
                        value={add.data.user_id}
                        onChange={(event) => add.setData('user_id', event.target.value)}
                        aria-label="Person"
                        className={`${fieldClass} w-full`}
                        disabled={users.length === 0}
                    >
                        {users.length === 0 && <option value="">No players left to add</option>}
                        {users.map((person) => (
                            <option key={person.id} value={person.id}>
                                {person.name}
                            </option>
                        ))}
                    </select>
                    <InputError message={add.errors.user_id} className="mt-2" />
                </div>
                <button
                    type="submit"
                    disabled={add.processing || users.length === 0}
                    className="h-10 rounded-full bg-[var(--tl-primary)] px-5 text-sm font-semibold text-[var(--tl-on-primary)] hover:bg-[var(--tl-primary-hover)] disabled:opacity-50"
                >
                    Add person
                </button>
            </form>
            {members.length === 0 ? (
                <p className="mt-4 text-sm text-[var(--tl-faded)]">No one is associated with this club yet.</p>
            ) : (
                <ul className="mt-4 divide-y divide-ink/10">
                    {members.map((member) => (
                        <li key={member.id} className="flex items-center justify-between gap-3 py-3">
                            <span>{member.name}</span>
                            <span className="flex items-center gap-2">
                                {adminIds.includes(member.id) && (
                                    <span className="rounded-full bg-[color-mix(in_srgb,var(--tl-primary)_15%,transparent)] px-3 py-1 text-xs font-medium text-[var(--tl-primary)]">
                                        Club admin
                                    </span>
                                )}
                                {canAssignAdmin && adminIds.includes(member.id) && member.id !== userId && (
                                    <button
                                        type="button"
                                        onClick={() =>
                                            api(`/api/clubs/${clubId}/users/${member.id}/admin`, {
                                                method: 'DELETE',
                                            }).then(onChanged)
                                        }
                                        className="h-9 rounded-full border border-ink/15 px-4 text-sm text-[var(--tl-faded)] hover:text-ink"
                                    >
                                        Remove club admin
                                    </button>
                                )}
                                {canAssignAdmin && !adminIds.includes(member.id) && (
                                    <button
                                        type="button"
                                        onClick={() =>
                                            api(`/api/clubs/${clubId}/users/${member.id}/admin`, {
                                                method: 'POST',
                                            }).then(onChanged)
                                        }
                                        className="h-9 rounded-full border border-ink/15 px-4 text-sm text-[var(--tl-faded)] hover:text-ink"
                                    >
                                        Make club admin
                                    </button>
                                )}
                                {!(member.id === userId && adminIds.includes(member.id)) && (
                                    <button
                                        type="button"
                                        onClick={() =>
                                            api(`/api/clubs/${clubId}/users/${member.id}`, { method: 'DELETE' }).then(
                                                onChanged,
                                            )
                                        }
                                        aria-label={`Remove ${member.name}`}
                                        className="grid size-10 place-items-center rounded-full border border-ink/15 text-[var(--tl-faded)] hover:text-ink"
                                    >
                                        <Trash2 className="size-4" />
                                    </button>
                                )}
                            </span>
                        </li>
                    ))}
                </ul>
            )}
        </div>
    );
}

function TeamRow({
    team,
    error,
    onChange,
    onRemoved,
    onDeleteError,
}: {
    team: Team;
    error?: string;
    onChange: (changes: Partial<Pick<Team, 'name' | 'shorthand_name'>>) => void;
    onRemoved: () => void;
    onDeleteError: (message: string) => void;
}) {
    const [confirming, setConfirming] = useState(false);

    async function remove() {
        try {
            await api(`/api/teams/${team.id}`, { method: 'DELETE' });
            onRemoved();
        } catch (error) {
            if (error instanceof ApiError) {
                onDeleteError('That team could not be removed.');
            }
        }
    }

    return (
        <li>
            <div className="grid gap-3 py-3 md:grid-cols-[1fr_10rem_6rem]">
                <div>
                    <input
                        value={team.name}
                        onChange={(event) => onChange({ name: event.target.value })}
                        form="club-details"
                        aria-label={`Name for ${team.name}`}
                        className={`${fieldClass} w-full`}
                        required
                        minLength={5}
                        maxLength={255}
                    />
                    <InputError message={error} className="mt-2" />
                </div>
                <input
                    value={team.shorthand_name ?? ''}
                    onChange={(event) => onChange({ shorthand_name: event.target.value || null })}
                    form="club-details"
                    placeholder="Shorthand"
                    aria-label={`Shorthand name for ${team.name}, read out by screen readers in games`}
                    title="Read out by screen readers in games. Left blank, they read the team's initials."
                    className={`${fieldClass} w-full`}
                    maxLength={20}
                />
                <div className="flex gap-2">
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
            </div>
            {confirming && (
                <p role="alert" className="pb-3 text-sm text-red-200">
                    This also takes the team out of events that aren&apos;t over, with its roster places and unplayed
                    fixtures there.
                </p>
            )}
        </li>
    );
}

function NewTeamRow({
    name,
    shorthand,
    error,
    onName,
    onShorthand,
    onDone,
}: {
    name: string;
    shorthand: string;
    error?: string;
    onName: (name: string) => void;
    onShorthand: (shorthand: string) => void;
    onDone: () => void;
}) {
    return (
        <li>
            <div className="grid gap-3 py-3 md:grid-cols-[1fr_10rem_6rem]">
                <div>
                    <input
                        value={name}
                        onChange={(event) => onName(event.target.value)}
                        form="club-details"
                        placeholder="Team name"
                        aria-label="Team name"
                        className={`${fieldClass} w-full`}
                        required
                        minLength={5}
                        maxLength={255}
                        autoFocus
                    />
                    <InputError message={error} className="mt-2" />
                </div>
                <input
                    value={shorthand}
                    onChange={(event) => onShorthand(event.target.value)}
                    form="club-details"
                    placeholder="Shorthand"
                    aria-label="Shorthand name, read out by screen readers in games"
                    title="Read out by screen readers in games. Left blank, they read the team's initials."
                    className={`${fieldClass} w-full`}
                    maxLength={20}
                />
                <button
                    type="button"
                    onClick={onDone}
                    className="h-10 rounded-full border border-ink/15 px-4 text-sm text-[var(--tl-faded)]"
                >
                    Cancel
                </button>
            </div>
        </li>
    );
}
