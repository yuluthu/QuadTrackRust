import { route } from '@/routes';

export const index = route('/events');
export const show = (event: number) => route(`/events/${event}`)();
