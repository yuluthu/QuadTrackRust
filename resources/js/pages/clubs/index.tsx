import { Head, Link, useForm, usePage } from '@inertiajs/react';
import { useEffect, useState } from 'react';
import type { FormEvent } from 'react';
import { ApiError, api } from '@/api/client';
import { AppHeader } from '@/components/app-header';
import InputError from '@/components/input-error';
import { clubTypeLabel, clubTypeOptions } from '@/lib/club-types';
import { teams as clubTeams } from '@/routes/clubs';

type Club = {
    id: number;
    name: string;
    logo: string | null;
    club_type: number;
    active: boolean;
    teams_count: number;
    players_count: number;
};

const fieldClass =
    'h-10 rounded-xl border border-ink/15 bg-[var(--tl-bg)] px-3 text-sm text-[var(--tl-text)] outline-none focus:border-[var(--tl-primary)]';

const fileClass =
    'block w-full text-sm text-[var(--tl-faded)] file:mr-3 file:h-10 file:rounded-full file:border-0 file:bg-[var(--tl-primary)] file:px-4 file:text-sm file:font-semibold file:text-[var(--tl-on-primary)]';

export default function ClubsIndex() {
    const siteAdmin = Boolean(usePage().props.auth.user?.is_admin);
    const [clubs, setClubs] = useState<Club[]>([]);
    const [locations, setLocations] = useState<string[]>([]);
    const [canAssignAdmin, setCanAssignAdmin] = useState(false);
    const [adminChoices, setAdminChoices] = useState<{ id: number; name: string }[]>([]);
    const [saving, setSaving] = useState(false);
    const [logo, setLogo] = useState<File | null>(null);
    const [logoKey, setLogoKey] = useState(0);
    const add = useForm({
        name: '',
        club_type: '1',
        location: '',
        active: '1',
        logo: '',
        admin_id: '',
    });

    function loadClubs() {
        void api<{
            clubs: Club[];
            locations: string[];
            canAssignAdmin: boolean;
            adminChoices: { id: number; name: string }[];
        }>('/api/clubs').then((data) => {
            setClubs(data.clubs);
            setLocations(data.locations);
            setCanAssignAdmin(data.canAssignAdmin);
            setAdminChoices(data.adminChoices);
        });
    }

    useEffect(() => {
        loadClubs();
    }, []);

    async function createClub(event: FormEvent) {
        event.preventDefault();
        add.clearErrors();
        setSaving(true);

        try {
            const body = new FormData();
            body.append('name', add.data.name);
            body.append('club_type', add.data.club_type);
            body.append('location', add.data.location);
            body.append('active', add.data.active);

            if (logo) {
                body.append('logo', logo);
            }

            if (canAssignAdmin) {
                body.append('admin_id', add.data.admin_id);
            }

            await api('/api/clubs', { method: 'POST', body });
            add.reset('name', 'admin_id');
            setLogo(null);
            setLogoKey((key) => key + 1);
            loadClubs();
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

    return (
        <>
            <Head title="Clubs" />
            <div className="min-h-screen bg-[var(--tl-bg)] text-[var(--tl-text)]">
                <AppHeader />
                <main className="mx-auto max-w-6xl px-5 py-12">
                    <h1 className="mt-2 text-4xl font-semibold tracking-tight">Clubs</h1>

                    {siteAdmin && (
                        <form
                            onSubmit={createClub}
                            className="mt-10 rounded-3xl border border-ink/10 bg-[var(--tl-highlight)] p-6"
                        >
                            <h2 className="text-lg font-semibold">Add a club</h2>
                            <div className="mt-4 grid gap-3 md:grid-cols-[minmax(0,1.2fr)_minmax(12rem,1fr)_11rem_10rem_auto] md:items-start">
                                <div>
                                    <input
                                        value={add.data.name}
                                        onChange={(event) => add.setData('name', event.target.value)}
                                        placeholder="Club name"
                                        className={`${fieldClass} w-full`}
                                        required
                                        minLength={5}
                                        maxLength={255}
                                    />
                                    <InputError message={add.errors.name} className="mt-2" />
                                </div>
                                <div>
                                    <select
                                        value={add.data.location}
                                        onChange={(event) => add.setData('location', event.target.value)}
                                        aria-label="Location"
                                        className={`${fieldClass} w-full`}
                                        required
                                    >
                                        <option value="">Town or city</option>
                                        {locations.map((place) => (
                                            <option key={place} value={place}>
                                                {place}
                                            </option>
                                        ))}
                                    </select>
                                    <InputError message={add.errors.location} className="mt-2" />
                                </div>
                                <div>
                                    <select
                                        value={add.data.club_type}
                                        onChange={(event) => add.setData('club_type', event.target.value)}
                                        aria-label="Club type"
                                        className={`${fieldClass} w-full`}
                                    >
                                        {clubTypeOptions.map((option) => (
                                            <option key={option.value} value={option.value}>
                                                {option.label}
                                            </option>
                                        ))}
                                    </select>
                                    <InputError message={add.errors.club_type} className="mt-2" />
                                </div>
                                <div>
                                    <select
                                        value={add.data.active}
                                        onChange={(event) => add.setData('active', event.target.value)}
                                        aria-label="Club status"
                                        className={`${fieldClass} w-full`}
                                    >
                                        <option value="1">Active</option>
                                        <option value="0">Inactive</option>
                                    </select>
                                    <InputError message={add.errors.active} className="mt-2" />
                                </div>
                                <button
                                    type="submit"
                                    disabled={saving}
                                    className="h-10 rounded-full bg-[var(--tl-primary)] px-5 text-sm font-semibold text-[var(--tl-on-primary)] hover:bg-[var(--tl-primary-hover)] disabled:opacity-50"
                                >
                                    Add club
                                </button>
                            </div>
                            <div className="mt-3 max-w-md">
                                <label className="text-sm text-[var(--tl-faded)]">Logo</label>
                                <input
                                    key={logoKey}
                                    type="file"
                                    accept="image/jpeg,image/png,image/webp,image/gif"
                                    aria-label="Club logo"
                                    onChange={(event) => setLogo(event.target.files?.[0] ?? null)}
                                    className={`${fileClass} mt-1`}
                                />
                                <InputError message={add.errors.logo} className="mt-2" />
                            </div>
                            {canAssignAdmin && (
                                <div className="mt-3 max-w-md">
                                    <label className="text-sm text-[var(--tl-faded)]">Club admin</label>
                                    <select
                                        value={add.data.admin_id}
                                        onChange={(event) => add.setData('admin_id', event.target.value)}
                                        aria-label="Club admin"
                                        className={`${fieldClass} mt-1 w-full`}
                                    >
                                        <option value="">Please select</option>
                                        {adminChoices.map((person) => (
                                            <option key={person.id} value={person.id}>
                                                {person.name}
                                            </option>
                                        ))}
                                    </select>
                                    <InputError message={add.errors.admin_id} className="mt-2" />
                                </div>
                            )}
                        </form>
                    )}

                    <ul className="mt-10 grid gap-4 sm:grid-cols-2">
                        {clubs.map((club) => (
                            <li key={club.id}>
                                <Link
                                    href={clubTeams(club.id)}
                                    className="block rounded-3xl border border-ink/10 bg-[var(--tl-highlight)] p-6 hover:border-[var(--tl-primary)]"
                                >
                                    <div className="flex items-start justify-between gap-3">
                                        <div className="flex items-center gap-3">
                                            {club.logo && (
                                                <img
                                                    src={club.logo}
                                                    alt=""
                                                    className="h-12 w-12 rounded-2xl object-cover"
                                                />
                                            )}
                                            <h2 className="text-xl font-semibold">{club.name}</h2>
                                        </div>
                                        <span
                                            className={
                                                club.active
                                                    ? 'rounded-full bg-[color-mix(in_srgb,var(--tl-primary)_15%,transparent)] px-3 py-1 text-xs font-medium text-[var(--tl-primary)]'
                                                    : 'rounded-full bg-ink/10 px-3 py-1 text-xs font-medium text-[var(--tl-dark)]'
                                            }
                                        >
                                            {club.active ? 'Active' : 'Inactive'}
                                        </span>
                                    </div>
                                    <p className="mt-3 text-sm text-[var(--tl-faded)]">
                                        {clubTypeLabel(club.club_type)}
                                        <span className="mx-2 text-[var(--tl-dark)]">·</span>
                                        {club.teams_count} {club.teams_count === 1 ? 'team' : 'teams'}
                                        <span className="mx-2 text-[var(--tl-dark)]">·</span>
                                        {club.players_count} {club.players_count === 1 ? 'player' : 'players'}
                                    </p>
                                </Link>
                            </li>
                        ))}
                    </ul>
                </main>
            </div>
        </>
    );
}
