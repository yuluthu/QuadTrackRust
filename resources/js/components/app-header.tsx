import { Link, usePage } from '@inertiajs/react';
import { Trophy } from 'lucide-react';
import { useState } from 'react';
import type { ReactNode } from 'react';
import { Breadcrumbs } from '@/components/breadcrumbs';
import { dashboard, home, login, logout, register } from '@/routes';
import { index as clubs } from '@/routes/clubs';
import { index as events } from '@/routes/events';
import { edit } from '@/routes/profile';
import type { BreadcrumbItem } from '@/types';

type Props = {
    breadcrumbs?: BreadcrumbItem[];
    /** A page's own controls, shown beside the menu button on phones. */
    actions?: ReactNode;
    /** Phones: a page's focus mode leaves only its actions in the header. */
    focused?: boolean;
};

export function AppHeader({ breadcrumbs = [], actions, focused = false }: Props) {
    const { auth, canRegister = true } = usePage<{
        canRegister?: boolean;
    }>().props;
    const signedIn = Boolean(auth.user);
    const [open, setOpen] = useState(false);

    return (
        <>
            <a
                href="#main"
                // Every page has one <main>; this saves giving each an id.
                onClick={(event) => {
                    const main = document.querySelector('main');

                    if (main) {
                        event.preventDefault();
                        main.tabIndex = -1;
                        main.focus();
                    }
                }}
                className="sr-only z-30 rounded-full bg-[var(--tl-primary)] px-4 py-2 text-sm font-semibold text-[var(--tl-on-primary)] focus:not-sr-only focus:fixed focus:top-3 focus:left-3"
            >
                Skip to content
            </a>
            <header className="sticky top-0 z-20 border-b border-ink/10 bg-[color-mix(in_srgb,var(--tl-bg)_90%,transparent)] text-[var(--tl-text)] backdrop-blur">
                <div
                    className={`mx-auto flex max-w-6xl items-center justify-between gap-4 px-5 py-4 ${focused ? 'max-md:py-1' : ''}`}
                >
                    <div className={`flex items-center gap-6 ${focused ? 'max-md:hidden' : ''}`}>
                        <Link href={home()} className="flex items-center gap-2 font-semibold tracking-tight">
                            <span className="grid size-8 place-items-center rounded-full bg-[var(--tl-primary)] text-[var(--tl-on-primary)]">
                                <Trophy className="size-4" />
                            </span>
                            {import.meta.env.VITE_APP_NAME}
                        </Link>
                        <nav className="hidden items-center gap-1 text-sm md:flex">
                            <SiteLinks signedIn={signedIn} siteAdmin={Boolean(auth.user?.is_admin)} />
                        </nav>
                    </div>
                    <div className="ml-auto flex items-center gap-3">
                        <nav className="hidden items-center gap-3 text-sm md:flex">
                            <AccountLinks signedIn={signedIn} canRegister={canRegister} />
                        </nav>
                        {actions && <div className="md:hidden">{actions}</div>}
                        {!focused && (
                            <button
                                type="button"
                                className="rounded-md border border-ink/15 px-3 py-1.5 text-sm md:hidden"
                                aria-expanded={open}
                                onClick={() => setOpen((value) => !value)}
                            >
                                Menu
                            </button>
                        )}
                    </div>
                </div>
                {open && !focused && (
                    <div className="flex flex-col gap-3 border-t border-ink/10 px-5 py-4 text-sm md:hidden">
                        <SiteLinks
                            signedIn={signedIn}
                            siteAdmin={Boolean(auth.user?.is_admin)}
                            onNavigate={() => setOpen(false)}
                        />
                        <div className="border-t border-ink/10" />
                        <AccountLinks signedIn={signedIn} canRegister={canRegister} onNavigate={() => setOpen(false)} />
                    </div>
                )}
            </header>
            {breadcrumbs.length > 1 && (
                <div className="border-b border-ink/10 text-[var(--tl-faded)]">
                    <div className="mx-auto flex h-12 w-full items-center px-5 md:max-w-6xl">
                        <Breadcrumbs breadcrumbs={breadcrumbs} />
                    </div>
                </div>
            )}
        </>
    );
}

function SiteLinks({
    signedIn,
    siteAdmin,
    onNavigate,
}: {
    signedIn: boolean;
    siteAdmin: boolean;
    onNavigate?: () => void;
}) {
    return (
        <>
            {signedIn && (
                <Link
                    href={dashboard()}
                    className="px-3 py-2 text-[var(--tl-faded)] hover:text-ink"
                    onClick={onNavigate}
                >
                    Dashboard
                </Link>
            )}
            <Link href={clubs()} className="px-3 py-2 text-[var(--tl-faded)] hover:text-ink" onClick={onNavigate}>
                Clubs
            </Link>
            <Link href={events()} className="px-3 py-2 text-[var(--tl-faded)] hover:text-ink" onClick={onNavigate}>
                Events
            </Link>
            {signedIn && siteAdmin && (
                <Link href="/admin" className="px-3 py-2 text-[var(--tl-faded)] hover:text-ink" onClick={onNavigate}>
                    Admin
                </Link>
            )}
        </>
    );
}

function AccountLinks({
    signedIn,
    canRegister,
    onNavigate,
}: {
    signedIn: boolean;
    canRegister: boolean;
    onNavigate?: () => void;
}) {
    if (signedIn) {
        return (
            <>
                <Link href={edit()} className="px-3 py-2 text-[var(--tl-faded)] hover:text-ink" onClick={onNavigate}>
                    Settings
                </Link>
                <Link
                    href={logout()}
                    as="button"
                    className="rounded-full bg-[var(--tl-primary)] px-4 py-2 text-left font-semibold text-[var(--tl-on-primary)] hover:bg-[var(--tl-primary-hover)]"
                    onClick={onNavigate}
                >
                    Log out
                </Link>
            </>
        );
    }

    return (
        <>
            {canRegister && (
                <Link href={register()} className="px-3 py-2 text-[var(--tl-text)] hover:text-ink" onClick={onNavigate}>
                    Register
                </Link>
            )}
            <Link
                href={login()}
                className="rounded-full bg-[var(--tl-primary)] px-4 py-2 font-semibold text-[var(--tl-on-primary)] hover:bg-[var(--tl-primary-hover)]"
                onClick={onNavigate}
            >
                Login
            </Link>
        </>
    );
}
