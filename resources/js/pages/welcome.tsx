import { Head, Link } from '@inertiajs/react';
import { AppHeader } from '@/components/app-header';
import Board from '@/components/board';
import type { BoardData } from '@/components/board';
import { index as events } from '@/routes/events';

type Board = BoardData;

export default function Welcome({ board }: { canRegister?: boolean; board: Board }) {
    return (
        <>
            <Head title={import.meta.env.VITE_APP_NAME} />
            <div className="min-h-screen bg-[var(--tl-bg)] text-[var(--tl-text)]">
                <AppHeader />

                <main id="top">
                    <section
                        className={`mx-auto grid max-w-6xl items-center gap-12 px-5 py-16 lg:grid-cols-[1.1fr_0.9fr] lg:py-24`}
                    >
                        <div>
                            <p
                                className={`mb-4 inline-flex items-center gap-2 rounded-full border border-[color-mix(in_srgb,var(--tl-primary)_30%,transparent)] bg-[color-mix(in_srgb,var(--tl-primary)_10%,transparent)] px-3 py-1 text-xs font-medium tracking-wide text-[var(--tl-primary)] uppercase`}
                            >
                                For clubs, leagues, and one-off cups
                            </p>
                            <h1 className="max-w-xl text-4xl leading-[1.05] font-semibold tracking-tight text-balance sm:text-6xl">
                                {import.meta.env.VITE_APP_NAME}
                            </h1>
                            <p className={`mt-5 max-w-lg text-lg leading-relaxed text-[var(--tl-text)]`}>
                                Recreating quadball scheduler but making it mine.
                            </p>
                            <div className="mt-8 flex flex-wrap items-center gap-3">
                                <Link
                                    href={events()}
                                    className={`rounded-full bg-[var(--tl-primary)] px-5 py-3 text-sm font-semibold text-[var(--tl-on-primary)] hover:bg-[var(--tl-primary)]`}
                                >
                                    View Events
                                </Link>
                            </div>
                        </div>

                        <Board initial={board} logos />
                    </section>
                </main>

                <footer className="border-t border-ink/10">
                    <div
                        className={`mx-auto flex max-w-6xl flex-col gap-2 px-5 py-8 text-sm text-[var(--tl-faded)] sm:flex-row sm:items-center sm:justify-between`}
                    >
                        <p>{import.meta.env.VITE_APP_NAME}</p>
                        <p>Clubs, teams, fixtures.</p>
                    </div>
                </footer>
            </div>
        </>
    );
}
