/** What the timekeeper is told, and from which game minute. */
export const releaseSchedule = [
    { minute: 18, text: 'Prepare the flag runner and call for seekers' },
    { minute: 19, text: 'Release the flag runner' },
    { minute: 20, text: 'Release the seekers' },
    { minute: 25, text: 'First handicap' },
    { minute: 30, text: 'Second handicap' },
    { minute: 35, text: 'Third handicap' },
];

/** How long each prompt stays up, in game seconds. */
export const releasePromptSeconds = 30;

/** The prompt due at this game time, or null between prompts. */
export function releasePrompt(gameSeconds: number): string | null {
    const due = releaseSchedule.find(
        ({ minute }) => gameSeconds >= minute * 60 && gameSeconds < minute * 60 + releasePromptSeconds,
    );

    return due?.text ?? null;
}
