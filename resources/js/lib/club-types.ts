export const clubTypeOptions = [
    { value: '1', label: 'Community' },
    { value: '2', label: 'University' },
] as const;

export function clubTypeLabel(type: number): string {
    return clubTypeOptions.find((option) => option.value === String(type))?.label ?? 'Community';
}
