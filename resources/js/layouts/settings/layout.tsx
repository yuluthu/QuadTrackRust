import { Link } from '@inertiajs/react';
import { useEffect } from 'react';
import type { CSSProperties, PropsWithChildren } from 'react';
import { AppHeader } from '@/components/app-header';
import { useCurrentUrl } from '@/hooks/use-current-url';
import { toUrl } from '@/lib/utils';
import { edit as editAppearance } from '@/routes/appearance';
import { edit } from '@/routes/profile';
import { edit as editSecurity } from '@/routes/security';

// The UI kit's colours, pointed at the site palette in app.css so they follow light/dark too.
const themeStyle = {
    '--background': 'var(--tl-bg)',
    '--foreground': 'var(--tl-text)',
    '--card': 'var(--tl-secondary)',
    '--card-foreground': 'var(--tl-text)',
    '--popover': 'var(--tl-secondary)',
    '--popover-foreground': 'var(--tl-text)',
    '--primary': 'var(--tl-primary)',
    '--primary-foreground': 'var(--tl-on-primary)',
    '--secondary': 'var(--tl-highlight)',
    '--secondary-foreground': 'var(--tl-text)',
    '--muted': 'var(--tl-highlight)',
    '--muted-foreground': 'var(--tl-faded)',
    '--accent': 'var(--tl-highlight)',
    '--accent-foreground': 'var(--tl-text)',
    '--border': 'color-mix(in srgb, var(--tl-ink) 15%, transparent)',
    '--input': 'color-mix(in srgb, var(--tl-ink) 15%, transparent)',
    '--ring': 'var(--tl-primary)',
} as CSSProperties;

const themeTokens = Object.entries(themeStyle);

const sections = [
    { title: 'Profile', href: edit() },
    { title: 'Security', href: editSecurity() },
    { title: 'Appearance', href: editAppearance() },
];

export default function SettingsLayout({ children }: PropsWithChildren) {
    const { isCurrentOrParentUrl } = useCurrentUrl();

    useEffect(() => {
        const root = document.documentElement;
        const previous = themeTokens.map(([key]) => [key, root.style.getPropertyValue(key)]);

        for (const [key, value] of themeTokens) {
            root.style.setProperty(key, String(value));
        }

        return () => {
            for (const [key, value] of previous) {
                if (value) {
                    root.style.setProperty(key, value);
                } else {
                    root.style.removeProperty(key);
                }
            }
        };
    }, []);

    return (
        <div className="min-h-screen bg-[var(--tl-bg)] text-[var(--tl-text)]">
            <AppHeader />
            <main className="mx-auto max-w-6xl px-5 py-12">
                <h1 className="text-4xl font-semibold tracking-tight">Settings</h1>
                <p className="mt-3 max-w-xl text-[var(--tl-faded)]">Manage your profile and account settings.</p>
                <div className="mt-8 flex flex-wrap gap-2" role="tablist" aria-label="Settings">
                    {sections.map((item) => {
                        const current = isCurrentOrParentUrl(item.href);

                        return (
                            <Link
                                key={toUrl(item.href)}
                                href={item.href}
                                role="tab"
                                aria-selected={current}
                                className={
                                    current
                                        ? 'inline-flex h-10 items-center rounded-full bg-[var(--tl-primary)] px-5 text-sm font-semibold text-[var(--tl-on-primary)]'
                                        : 'inline-flex h-10 items-center rounded-full border border-ink/15 px-5 text-sm text-[var(--tl-faded)] hover:text-ink'
                                }
                            >
                                {item.title}
                            </Link>
                        );
                    })}
                </div>
                <section className="mt-6 max-w-2xl rounded-3xl border border-ink/10 bg-[var(--tl-secondary)] px-6 py-6 [&_button]:rounded-full [&_input]:h-10 [&_input]:rounded-xl [&_input]:bg-[var(--tl-bg)]">
                    {children}
                </section>
            </main>
        </div>
    );
}
