import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';
import { api, ApiError } from './client';

const socket = vi.hoisted(() => ({ id: undefined as string | undefined }));

vi.mock('@laravel/echo-react', () => ({
    echoIsConfigured: () => true,
    echo: () => ({ socketId: () => socket.id }),
}));

const fetchMock = vi.fn<typeof fetch>();

function sent() {
    const options = fetchMock.mock.calls[0][1];

    return { ...options, headers: options?.headers as Record<string, string> };
}

beforeEach(() => {
    socket.id = undefined;
    fetchMock.mockReset();
    vi.stubGlobal('fetch', fetchMock);
    vi.stubGlobal('document', { cookie: 'font=default; XSRF-TOKEN=a%2Fb%3D' });
});

afterEach(() => vi.unstubAllGlobals());

describe('api', () => {
    it('sends JSON with the decoded token and returns the answer', async () => {
        fetchMock.mockResolvedValue(Response.json({ id: 3 }));

        await expect(api('/api/teams', { method: 'POST', body: { name: 'Owls' } })).resolves.toEqual({ id: 3 });

        expect(sent().method).toBe('POST');
        expect(sent().body).toBe('{"name":"Owls"}');
        expect(sent().headers['X-XSRF-TOKEN']).toBe('a/b=');
        expect(sent().headers['Content-Type']).toBe('application/json');
    });

    it('leaves the content type of a form to the browser', async () => {
        fetchMock.mockResolvedValue(Response.json({}));
        const body = new FormData();

        await api('/api/clubs', { method: 'POST', body });

        expect(sent().body).toBe(body);
        expect(sent().headers).not.toHaveProperty('Content-Type');
    });

    it('names its socket, when connected, so its own change is not sent back', async () => {
        fetchMock.mockImplementation(async () => Response.json({}));

        await api('/api/board');
        expect(sent().headers).not.toHaveProperty('X-Socket-ID');

        fetchMock.mockClear();
        socket.id = '123.456';
        await api('/api/board');
        expect(sent().headers['X-Socket-ID']).toBe('123.456');
    });

    it('gives the first message for each invalid field', async () => {
        fetchMock.mockResolvedValue(
            Response.json({ errors: { name: ['Too short.', 'Taken.'], pitch: 'In use.' } }, { status: 422 }),
        );

        const error = await api('/api/events').catch((failure: unknown) => failure);

        expect(error).toBeInstanceOf(ApiError);
        expect(error).toMatchObject({ status: 422, errors: { name: 'Too short.', pitch: 'In use.' } });
    });

    it('fails with the status of any other error, and returns nothing for a 204', async () => {
        fetchMock.mockResolvedValueOnce(new Response('Server error', { status: 500 }));
        await expect(api('/api/board')).rejects.toMatchObject({ status: 500, errors: {} });

        fetchMock.mockResolvedValueOnce(new Response(null, { status: 204 }));
        await expect(api('/api/teams/1', { method: 'DELETE' })).resolves.toBeUndefined();
    });
});
