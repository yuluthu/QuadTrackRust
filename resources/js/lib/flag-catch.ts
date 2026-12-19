/** "*" after the score of the team that caught the flag, "°" after the other team's. */
export function flagMark(teamId: number, flagCatchTeamId: number | null | undefined): string {
    if (flagCatchTeamId === null || flagCatchTeamId === undefined) {
        return '';
    }

    return teamId === flagCatchTeamId ? '*' : '°';
}
