# Symfony

The `nativella/symfony-bundle` package runs a Symfony application in Nativella. It does four things:

- registers the native APIs as services
- dispatches native events through the event dispatcher
- migrates the database when the application starts
- adds a Nativella panel to the profiler

The [Notes demo](../demos/symfony) is a complete Symfony application built with it.

![The Notes demo, a Symfony application, in a macOS window: the list of notes on the left, and the “Launch checklist” note on the right, with its Edit, Unpin, Copy, Copy as rich text, Export… and Delete buttons](images/notes-macos.webp)

## Installation

```bash
composer require nativella/symfony-bundle
```

It brings `nativella/nativella`, the native APIs. The bundle needs PHP 8.4 or later, and Symfony 7.4 or 8.

> [!IMPORTANT]
> `composer require` does not enable the bundle, because there is no Flex recipe yet. Add it to `config/bundles.php` yourself, or the native APIs are not services and no native event reaches your listeners.

```php title="config/bundles.php"
return [
    // ...
    Nativella\Symfony\NativellaBundle::class => ['all' => true],
];
```

Then run the application, with the [`nativella` command](installation.md):

```bash
nativella run .
```

It needs nothing else to open in a window. Nativella serves Symfony's front controller, `public/index.php`, as it is.

## The APIs are services

Every API class is a service named after its class. Inject `Nativella\Window`, `Nativella\Dialog`, `Nativella\Notification`… wherever you need them. `Nativella\Nativella` holds them all.

```php title="src/Controller/NoteController.php"
use Nativella\Dialog;
use Nativella\Dialog\MessageKind;
use Symfony\Component\HttpFoundation\RedirectResponse;
use Symfony\Component\Routing\Attribute\Route;
use Symfony\Component\Security\Http\Attribute\IsCsrfTokenValid;

#[Route('/notes/{id}/delete', methods: ['POST'])]
#[IsCsrfTokenValid('delete-note')]
public function delete(Note $note, Dialog $dialog): RedirectResponse
{
    if ($dialog->confirm(\sprintf('Delete "%s"?', $note->getTitle()), kind: MessageKind::Warning, okLabel: 'Delete')) {
        $this->notes->remove($note);
        $this->entityManager->flush();
    }

    return $this->redirectToRoute('note_index', status: 303);
}
```

The application also runs in a browser, through a web server or `php -S`. Protect the forms that change data from other sites, as you would on the web.

Here, `#[IsCsrfTokenValid]` (from `symfony/security-bundle`) checks the `_token` field that the form sends, `{{ csrf_token('delete-note') }}`.

## Native events are Symfony events

The bundle answers `POST /_nativella/event` before the router and the firewall run. It dispatches the event object through the event dispatcher, named after its class. A listener gets it by type, as in the two examples below.

> [!NOTE]
> Native events are handled before the firewall and the locale listeners, so there is no user (`getUser()` is null), and translations use the default locale. The session is there, though (the runtime sends its cookie with native events too), so read what you need from it.

```php title="src/EventListener/BootListener.php"
namespace App\EventListener;

use Nativella\Event\AppBooted;
use Nativella\Exception\NativeCallException;
use Nativella\GlobalShortcut;
use Nativella\Menu;
use Nativella\Menu\MenuItem;
use Psr\Log\LoggerInterface;
use Symfony\Component\EventDispatcher\Attribute\AsEventListener;

#[AsEventListener]
final readonly class BootListener
{
    public function __construct(
        private GlobalShortcut $globalShortcut,
        private LoggerInterface $logger,
        private Menu $menu,
    ) {
    }

    public function __invoke(AppBooted $event): void
    {
        $this->menu->set(
            MenuItem::submenu(
                'File',
                MenuItem::link('note.new', 'New note', '/notes/new', 'CmdOrCtrl+N'),
                MenuItem::action('note.import', 'Import…', 'CmdOrCtrl+O'),
                MenuItem::separator(),
                MenuItem::action('app.quit', 'Quit', 'CmdOrCtrl+Q'),
            ),
            MenuItem::editMenu(),
        );

        try {
            $this->globalShortcut->register('CmdOrCtrl+Shift+N');
        } catch (NativeCallException $e) {
            // Another application holds it: the application works without.
            $this->logger->warning('The global shortcut is not available.', ['exception' => $e]);
        }
    }
}
```

```php title="src/EventListener/MenuListener.php"
namespace App\EventListener;

use Nativella\App;
use Nativella\Event\MenuItemClicked;
use Symfony\Component\EventDispatcher\Attribute\AsEventListener;

#[AsEventListener]
final readonly class MenuListener
{
    public function __construct(
        private App $app,
    ) {
    }

    public function __invoke(MenuItemClicked $event): void
    {
        if ('app.quit' === $event->id) {
            $this->app->quit();
        }
    }
}
```

Only the runtime reaches that endpoint, because the bundle checks `$_SERVER['NATIVELLA_INTERNAL']`, which a page cannot set. [Lifecycle and events](lifecycle.md#native-events) lists every event and its properties.

After its own class, the bundle also dispatches every event as a `Nativella\Event\NativeEvent`, with its `name` and its raw `payload`. Listen to it for all the events, or for one that this version of the package has no class for.

A native call that fails throws a `NativeCallException`, which says why with a `kind`. See [Errors](plain-php.md#errors).

## The database

Point Doctrine at the [data directory](configuration.md#the-data-directory). In `.env`:

```dotenv title=".env"
DATABASE_URL="sqlite:///${NATIVELLA_DATA_DIR:-%kernel.project_dir%/var}/app.db"
```

In Nativella, the database is `app.db` in the application's data directory. Outside Nativella (`bin/console`, `symfony serve`, the tests), it falls back to `var/app.db`.

With `doctrine/doctrine-migrations-bundle` installed, the bundle runs the pending migrations when the application starts, on `AppBooted`, before the application's listeners. A desktop application has no deployment step, so every user's database follows the code.

Write migrations as usual, with `bin/console make:migration` or `doctrine:migrations:diff`. See [Database](database.md).

When a migrations directory from the configuration does not exist, no migration runs, and the bundle logs a warning. Git keeps no empty directory, so a new project may have none yet.

## The secret

Symfony signs and encrypts with `framework.secret`. Every user gets the same copy of `.env`, so a secret there would be shared by every installation. The runtime gives each installation its own, as `NATIVELLA_SECRET`:

```yaml title="config/packages/framework.yaml"
parameters:
    app.secret: '%env(APP_SECRET)%'

framework:
    # Each installation has its own secret in Nativella, APP_SECRET elsewhere.
    secret: '%env(default:app.secret:NATIVELLA_SECRET)%'
```

## Configuration

```yaml title="config/packages/nativella.yaml"
nativella:
    # Runs the Doctrine migrations when the application starts.
    migrate_on_boot: true

when@test:
    nativella:
        # Answers native calls with Nativella\Client\FakeClient.
        fake_client: true
```

| Option | Default | |
|---|---|---|
| `migrate_on_boot` | `true` | Runs the Doctrine migrations on `AppBooted`. Needs the DoctrineMigrationsBundle. |
| `fake_client` | `false` | Replaces the client with `Nativella\Client\FakeClient`. See [Testing](#testing). |

## Twig

| Function | |
|---|---|
| `nativella_is_native()` | Whether native calls work: Nativella shows the page, or the tests use the [fake client](#testing). Offer native features only then. |
| `nativella_is_mobile()` | Whether the application runs on a phone or a tablet. |
| `nativella_platform()` | `linux`, `macos`, `windows`, `android`, `ios`, or null outside Nativella. |

```twig title="templates/note/show.html.twig"
{% if nativella_is_native() %}
    <form method="post" action="{{ path('note_export', {id: note.id}) }}">
        <button>Export…</button>
    </form>
{% endif %}
```

`url()` and `absolute_url()` work too. Symfony believes it is served from `http://localhost/`, so the runtime rewrites those URLs to the window's address in HTML URL attributes and CSS `url()`.

In JSON and scripts, use `path()`. Only `fetch()`, `XMLHttpRequest` and `EventSource` requests to `http://localhost/` are brought back to the application. See [Pages and JavaScript](javascript.md#links-and-absolute-urls).

## The profiler

In the `dev` environment, with the WebProfilerBundle, the toolbar gets a Nativella panel. It lists every native call of the request, with its payload, its result or its error, and its duration.

Profiles are written to disk, so the values of `secrets.*` calls show as `******`.

## Testing

With `fake_client: true` in the `test` environment, the container holds a `Nativella\Client\FakeClient` instead of the real client, and the application behaves as in Nativella. `isNative()` on the `Nativella\Nativella` service and `nativella_is_native()` are true. Tests fetch the fake to queue answers and check the calls:

```php title="tests/Controller/NoteControllerTest.php"
use Nativella\Client\FakeClient;
use Symfony\Bundle\FrameworkBundle\Test\WebTestCase;

final class NoteControllerTest extends WebTestCase
{
    public function testDeletingANoteAsksFirst(): void
    {
        $client = static::createClient();
        $native = static::getContainer()->get(FakeClient::class);
        $native->respond('dialog.confirm', ['confirmed' => true]);

        // From the page, as the user does: the form carries its CSRF token.
        $client->request('GET', '/notes/1');
        $client->submitForm('Delete');

        $this->assertResponseRedirects('/notes', 303);
        $this->assertCount(1, $native->calls('dialog.confirm'));
    }
}
```

To test a listener of a native event, post the event as the runtime does:

```php
$client->request(
    'POST',
    '/_nativella/event',
    server: ['NATIVELLA_INTERNAL' => '1', 'CONTENT_TYPE' => 'application/json'],
    content: json_encode(['name' => 'menu.itemClicked', 'payload' => ['id' => 'app.quit', 'checked' => null]]),
);

$this->assertResponseStatusCodeSame(204);
$this->assertCount(1, $native->calls('app.quit'));
```

The names and the payloads are those of [Lifecycle and events](lifecycle.md#native-events). [Testing](testing.md) explains the fake client and its default answers.

## Running in a browser

The application still runs with `symfony serve` or any web server, which is handy for working on templates. The native APIs throw a `RuntimeUnavailableException` there.

Guard what must keep working with `isNative()` on the `Nativella\Nativella` service in PHP, and `nativella_is_native()` in Twig. Both are true under the fake client, so the tests go through the native code.

`Nativella\Runtime::isAvailable()` only tells whether PHP runs in Nativella.
