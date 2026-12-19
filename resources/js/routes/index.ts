// Hand-written stand-ins for the routes Wayfinder generated from the PHP app: `href={home()}` and `<Form {...store.form()}>`.
type Method = 'get' | 'post' | 'put' | 'patch' | 'delete';

export function route(url: string, method: Method = 'get') {
    const definition = () => ({ url, method });
    definition.url = () => url;
    definition.form = () => ({ action: url, method });

    return definition;
}

export const home = route('/');
export const dashboard = route('/dashboard');
export const login = route('/login');
export const logout = route('/logout', 'post');
export const register = route('/register');
