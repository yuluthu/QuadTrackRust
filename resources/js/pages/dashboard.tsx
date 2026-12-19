import { Head, usePage } from '@inertiajs/react';
import { AppHeader } from '@/components/app-header';
import Board from '@/components/board';

export default function Dashboard() {
    const { auth } = usePage().props;
    const name = auth.user?.name ?? 'there';

    return (
        <>
            <Head title="Dashboard" />
            <div className="min-h-screen bg-[var(--tl-bg)] text-[var(--tl-text)]">
                <AppHeader />

                <main className="mx-auto max-w-6xl px-5 py-12">
                    <h1 className="mt-2 text-4xl font-semibold tracking-tight">Good to see you, {name}.</h1>

                    <Board logos roster className="mt-10" />
                </main>
            </div>
        </>
    );
}
