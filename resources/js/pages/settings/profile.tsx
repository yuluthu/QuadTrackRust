import { Transition } from '@headlessui/react';
import { Form, Head, usePage } from '@inertiajs/react';
import Heading from '@/components/heading';
import InputError from '@/components/input-error';
import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import * as ProfileController from '@/routes/profile';
import { edit } from '@/routes/profile';

type RefereeTest = { id: number; name: string; passed: boolean };

export default function Profile({ refereeTests }: { refereeTests: RefereeTest[] }) {
    const { auth } = usePage().props;

    return (
        <>
            <Head title="Profile settings" />

            <h1 className="sr-only">Profile settings</h1>

            <div className="space-y-6">
                <Heading variant="small" title="Profile information" description="Update your name and email address" />

                <Form
                    {...ProfileController.update.form()}
                    options={{
                        preserveScroll: true,
                    }}
                    className="space-y-6"
                >
                    {({ processing, recentlySuccessful, errors }) => (
                        <>
                            <div className="grid gap-2">
                                <Label htmlFor="name">Name</Label>

                                <Input
                                    id="name"
                                    className="mt-1 block w-full"
                                    defaultValue={auth.user.name}
                                    name="name"
                                    required
                                    autoComplete="name"
                                    placeholder="Full name"
                                />

                                <InputError className="mt-2" message={errors.name} />
                            </div>

                            <div className="grid gap-2">
                                <Label htmlFor="email">Email address</Label>

                                <Input
                                    id="email"
                                    type="email"
                                    className="mt-1 block w-full"
                                    defaultValue={auth.user.email}
                                    name="email"
                                    required
                                    autoComplete="username"
                                    placeholder="Email address"
                                />

                                <InputError className="mt-2" message={errors.email} />
                            </div>

                            <fieldset className="grid gap-3">
                                <legend className="text-sm font-medium">Referee tests</legend>
                                <p className="text-sm text-muted-foreground">
                                    Tick the tests you've passed. Event admins can then schedule you for those positions
                                    in games.
                                </p>
                                {refereeTests.map((test) => (
                                    <div key={test.id} className="flex items-center space-x-3">
                                        <Checkbox
                                            id={`referee-test-${test.id}`}
                                            name="tests[]"
                                            value={String(test.id)}
                                            defaultChecked={test.passed}
                                        />
                                        <Label htmlFor={`referee-test-${test.id}`}>{test.name}</Label>
                                    </div>
                                ))}
                                <InputError message={errors.tests} />
                            </fieldset>

                            <div className="flex items-center gap-4">
                                <Button disabled={processing} data-test="update-profile-button">
                                    Save
                                </Button>

                                <Transition
                                    show={recentlySuccessful}
                                    enter="transition ease-in-out"
                                    enterFrom="opacity-0"
                                    leave="transition ease-in-out"
                                    leaveTo="opacity-0"
                                >
                                    <p className="text-sm text-[var(--tl-faded)]">Saved</p>
                                </Transition>
                            </div>
                        </>
                    )}
                </Form>
            </div>
        </>
    );
}

Profile.layout = {
    breadcrumbs: [
        {
            title: 'Profile settings',
            href: edit(),
        },
    ],
};
