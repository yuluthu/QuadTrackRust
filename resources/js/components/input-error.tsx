import { useEffect, useId, useRef } from 'react';
import type { HTMLAttributes } from 'react';
import { cn } from '@/lib/utils';

const fieldSelector = 'input, select, textarea';

/**
 * The form field an error belongs to: the nearest field before it, as forms here put the
 * message straight after its field (or after a wrapper holding it).
 */
function fieldBefore(error: Element): Element | null {
    for (let sibling = error.previousElementSibling; sibling; sibling = sibling.previousElementSibling) {
        if (sibling.matches(fieldSelector)) {
            return sibling;
        }

        const inside = sibling.querySelectorAll(fieldSelector);

        if (inside.length > 0) {
            return inside[inside.length - 1];
        }
    }

    return null;
}

export default function InputError({
    message,
    className = '',
    ...props
}: HTMLAttributes<HTMLParagraphElement> & { message?: string }) {
    const generatedId = useId();
    const id = props.id ?? generatedId;
    const ref = useRef<HTMLParagraphElement>(null);

    // Screen readers then read the error with the field and flag the field as invalid.
    // shortcut: finds the field from the page layout; pass ids by hand if a form breaks the pattern.
    useEffect(() => {
        const field = message && ref.current ? fieldBefore(ref.current) : null;

        if (!field) {
            return;
        }

        const described = field.getAttribute('aria-describedby');
        field.setAttribute('aria-describedby', described ? `${described} ${id}` : id);
        field.setAttribute('aria-invalid', 'true');

        return () => {
            const rest = (field.getAttribute('aria-describedby') ?? '')
                .split(' ')
                .filter((token) => token !== '' && token !== id);

            if (rest.length > 0) {
                field.setAttribute('aria-describedby', rest.join(' '));
            } else {
                field.removeAttribute('aria-describedby');
            }

            field.removeAttribute('aria-invalid');
        };
    }, [message, id]);

    return message ? (
        <p {...props} id={id} ref={ref} className={cn('text-sm text-red-600 dark:text-red-400', className)}>
            {message}
        </p>
    ) : null;
}
