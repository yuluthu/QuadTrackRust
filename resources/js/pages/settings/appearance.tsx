import { Head } from '@inertiajs/react';
import { useState } from 'react';
import AppearanceTabs from '@/components/appearance-tabs';
import Heading from '@/components/heading';
import { setCookie } from '@/hooks/use-appearance';
import { cn } from '@/lib/utils';
import { edit as editAppearance } from '@/routes/appearance';

type Option = {
    value: string;
    label: string;
    // The class this choice puts on <html>; the server sets it from the same cookie on load.
    htmlClass: string | null;
    labelClass?: string;
};

export default function Appearance() {
    return (
        <>
            <Head title="Appearance settings" />

            <h1 className="sr-only">Appearance settings</h1>

            <div className="space-y-6">
                <Heading
                    variant="small"
                    title="Appearance settings"
                    description="Update your account's appearance settings"
                />
                <AppearanceTabs />

                <DeviceChoice
                    title="Font"
                    description="OpenDyslexic can make text easier to read for some people with dyslexia. This is saved on this device."
                    cookie="font"
                    options={[
                        {
                            value: 'default',
                            label: 'Standard',
                            htmlClass: null,
                        },
                        {
                            value: 'opendyslexic',
                            label: 'OpenDyslexic',
                            htmlClass: 'dyslexic-font',
                            labelClass: "font-['OpenDyslexic']",
                        },
                    ]}
                />

                <DeviceChoice
                    title="Text size"
                    description="Makes all text and controls bigger. This is saved on this device."
                    cookie="text_size"
                    options={[
                        {
                            value: 'default',
                            label: 'Standard',
                            htmlClass: null,
                        },
                        {
                            value: 'large',
                            label: 'Large',
                            htmlClass: 'text-scale-large',
                        },
                        {
                            value: 'larger',
                            label: 'Larger',
                            htmlClass: 'text-scale-larger',
                        },
                    ]}
                />
            </div>
        </>
    );
}

/** A setting kept in a cookie on this device and applied as a class on <html>. */
function DeviceChoice({
    title,
    description,
    cookie,
    options,
}: {
    title: string;
    description: string;
    cookie: string;
    options: Option[];
}) {
    const [chosen, setChosen] = useState(
        () =>
            options.find(
                (option) =>
                    option.htmlClass !== null &&
                    typeof document !== 'undefined' &&
                    document.documentElement.classList.contains(option.htmlClass),
            )?.value ?? 'default',
    );

    function choose(choice: Option) {
        setChosen(choice.value);
        setCookie(cookie, choice.value);

        for (const option of options) {
            if (option.htmlClass !== null) {
                document.documentElement.classList.toggle(option.htmlClass, option === choice);
            }
        }
    }

    return (
        <div className="space-y-3">
            <Heading variant="small" title={title} description={description} />
            <div
                role="radiogroup"
                aria-label={title}
                className="inline-flex gap-1 rounded-full border border-ink/15 bg-[var(--tl-bg)] p-1"
            >
                {options.map((option) => (
                    <button
                        key={option.value}
                        type="button"
                        role="radio"
                        aria-checked={chosen === option.value}
                        onClick={() => choose(option)}
                        className={cn(
                            'rounded-full px-3.5 py-1.5 text-sm transition-colors',
                            option.labelClass,
                            chosen === option.value
                                ? 'bg-[var(--tl-primary)] font-semibold text-[var(--tl-on-primary)]'
                                : 'text-[var(--tl-faded)] hover:text-ink',
                        )}
                    >
                        {option.label}
                    </button>
                ))}
            </div>
        </div>
    );
}

Appearance.layout = {
    breadcrumbs: [
        {
            title: 'Appearance settings',
            href: editAppearance(),
        },
    ],
};
