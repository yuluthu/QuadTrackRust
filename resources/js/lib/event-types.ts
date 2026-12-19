export const eventTypeOptions = [
    { value: '1', label: 'Cup' },
    { value: '2', label: 'League' },
    { value: '3', label: 'Friendly' },
] as const;

export function eventTypeLabel(type: number): string {
    return eventTypeOptions.find((option) => option.value === String(type))?.label ?? 'Cup';
}
