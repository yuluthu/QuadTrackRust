import { Link } from '@inertiajs/react';
import { Trophy } from 'lucide-react';
import { home } from '@/routes';
import type { AuthLayoutProps } from '@/types';

export default function AuthSimpleLayout({ children, title, description }: AuthLayoutProps) {
    return (
        <div className="flex min-h-svh flex-col items-center justify-center bg-[var(--tl-bg)] px-5 py-10 text-[var(--tl-text)]">
            <div className="w-full max-w-md rounded-3xl border border-ink/10 bg-[var(--tl-highlight)] p-8 shadow-[0_30px_80px_-40px_rgba(200,162,200,0.45)]">
                <div className="mb-8 flex flex-col items-center gap-3 text-center">
                    <Link href={home()} className="flex items-center gap-2 font-semibold tracking-tight">
                        <span className="grid size-8 place-items-center rounded-full bg-[var(--tl-primary)] text-[var(--tl-on-primary)]">
                            <Trophy className="size-4" />
                        </span>
                        {import.meta.env.VITE_APP_NAME}
                    </Link>
                    <div className="space-y-2">
                        <h1 className="text-2xl font-semibold tracking-tight">{title}</h1>
                        <p className="text-sm text-[var(--tl-faded)]">{description}</p>
                    </div>
                </div>
                <div className="[&_.text-muted-foreground]:text-[var(--tl-faded)] [&_a]:font-medium [&_a]:text-[var(--tl-primary)] [&_a]:no-underline hover:[&_a]:underline [&_button[data-slot=checkbox]]:border-ink/30 [&_button[data-slot=checkbox]]:bg-[var(--tl-bg)] [&_button[data-slot=checkbox][data-state=checked]]:border-[var(--tl-primary)] [&_button[data-slot=checkbox][data-state=checked]]:bg-[var(--tl-primary)] [&_button[data-slot=checkbox][data-state=checked]]:text-[var(--tl-bg)] [&_button[type=submit]]:rounded-full [&_button[type=submit]]:bg-[var(--tl-primary)] [&_button[type=submit]]:text-[var(--tl-on-primary)] [&_button[type=submit]]:hover:bg-[var(--tl-primary-hover)] [&_input]:rounded-xl [&_input]:border-ink/15 [&_input]:bg-[var(--tl-bg)] [&_input]:text-[var(--tl-text)] [&_input]:placeholder:text-[var(--tl-dark)] [&_label]:text-[var(--tl-faded)]">
                    {children}
                </div>
            </div>
        </div>
    );
}
