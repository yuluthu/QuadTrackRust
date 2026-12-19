import { route } from '@/routes';

export const index = route('/clubs');
export const teams = (club: number) => route(`/clubs/${club}/teams`)();
