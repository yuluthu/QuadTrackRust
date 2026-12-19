import { describe, expect, it } from 'vite-plus/test';
import { releasePrompt } from './release-prompts';

describe('releasePrompt', () => {
    it('prompts at each release and handicap minute, for 30 seconds', () => {
        expect(releasePrompt(17 * 60 + 59)).toBeNull();
        expect(releasePrompt(18 * 60)).toBe('Prepare the flag runner and call for seekers');
        expect(releasePrompt(18 * 60 + 29)).toBe('Prepare the flag runner and call for seekers');
        expect(releasePrompt(18 * 60 + 30)).toBeNull();
        expect(releasePrompt(19 * 60 + 5)).toBe('Release the flag runner');
        expect(releasePrompt(20 * 60)).toBe('Release the seekers');
        expect(releasePrompt(25 * 60)).toBe('First handicap');
        expect(releasePrompt(30 * 60)).toBe('Second handicap');
        expect(releasePrompt(35 * 60)).toBe('Third handicap');
        expect(releasePrompt(40 * 60)).toBeNull();
    });
});
