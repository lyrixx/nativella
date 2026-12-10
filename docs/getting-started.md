# Getting started

This page takes you from an empty directory to a desktop application, in plain PHP. With a framework the steps are the same, with less code: [Symfony](symfony.md) and [Laravel](laravel.md) say what changes.

You need the `nativella` command: see [Installation](installation.md).

## 1. A PHP application

Nativella serves any directory that has a `public/index.php`:

```bash
mkdir -p hello/public
cd hello
```

```php title="public/index.php"
<?php

$name = htmlspecialchars($_GET['name'] ?? 'world');
?>
<!doctype html>
<html lang="en">
<meta charset="utf-8">
<title>Hello</title>
<h1>Hello, <?= $name ?>!</h1>
<form>
    <input name="name" placeholder="Your name" autofocus>
    <button>Greet me</button>
</form>
```

Run it:

```bash
nativella run .
```

A window opens on the page. Submit the form and `$_GET` is filled, as behind any web server, except that no server started.

You can check it: `ss -ltnp` shows no new port. The request went from the webview to PHP inside the `nativella` process.

### Reloading

When you change `index.php` and save, the window reloads. `nativella run` watches the project files and reloads every window once they stop changing. The window shows the new code, because opcache checks the files on every request.

The watcher ignores the files that the application, its tools and your editor write:

- `var/`, `storage/`, `bootstrap/cache/`, `vendor/`, `node_modules/` and `.git/`
- the data directory
- logs and SQLite databases, wherever the application writes them: `*.log`, `*.sqlite`, `*.db` and their journals
- the files editors keep aside, such as `.index.php.swp` and `index.php~`

A file whose name starts with a dot, such as `.env`, does not reload the windows either.

A [standalone executable](building.md) does not watch anything. Set `NATIVELLA_RELOAD=0` to turn the watcher off.

## 2. Give it a name

The window is titled after the directory. To name the application, add this to `composer.json`:

```json title="composer.json"
{
    "name": "acme/hello",
    "extra": {
        "nativella": {
            "name": "Hello",
            "identifier": "com.acme.hello",
            "window": { "width": 520, "height": 360, "resizable": false }
        }
    }
}
```

The identifier names the directory where the application keeps its data, so pick it once. [Configuration](configuration.md) lists every key.

## 3. Call native code

Install the PHP package:

```bash
composer require nativella/nativella
```

Then call it from the page:

```php title="public/index.php"
<?php

use Nativella\Nativella;

require __DIR__.'/../vendor/autoload.php';

$native = Nativella::create();

if ('POST' === $_SERVER['REQUEST_METHOD'] && '/notify' === $_SERVER['REQUEST_URI']) {
    $native->notification->send('Hello', 'From PHP, through a desktop notification.');

    header('Location: /', true, 303);

    return;
}
?>
<!doctype html>
<html lang="en">
<meta charset="utf-8">
<title>Hello</title>
<form method="post" action="/notify">
    <button>Notify me</button>
</form>
```

When you click the button, a notification shows up and the page comes back.

The 303 redirect works although WebKit follows no redirect for a custom scheme: the runtime follows it for the page. [How it works](how-it-works.md) has the details.

The path check is needed, because the button is not the only thing that posts to the application. The runtime sends it native events as `POST /_nativella/event` (step 4), when it starts and each time a window gains or loses focus. Without the check, each of them would send a notification.

## 4. React to native events

Step 3 only calls native code. Sometimes things go the other way round: the application started, a menu item was clicked, files were dropped on a window, a timer fired. PHP hears about them through native events.

If your application reacts to none of them, skip this step. With [Symfony](symfony.md#native-events-are-symfony-events) and [Laravel](laravel.md#native-events-are-laravel-events), a listener does what the code below does by hand.

Native events reach PHP as requests to `POST /_nativella/event`, which only the runtime can send. `EventFactory::fromGlobals()` turns such a request into an event object, and returns null for every other request. Put it at the top of the front controller:

```php title="public/index.php"
<?php

use Nativella\Event\AppBooted;
use Nativella\Event\EventFactory;
use Nativella\Event\MenuItemClicked;
use Nativella\Menu\MenuItem;
use Nativella\Menu\Role;
use Nativella\Nativella;

require __DIR__.'/../vendor/autoload.php';

$native = Nativella::create();

if (null !== $event = EventFactory::fromGlobals()) {
    if ($event instanceof AppBooted) {
        $native->menu->set(
            MenuItem::submenu(
                'File',
                MenuItem::action('hello', 'Say hello', 'CmdOrCtrl+H'),
                MenuItem::separator(),
                MenuItem::role(Role::Quit),
            ),
            MenuItem::editMenu(),
        );
    } elseif ($event instanceof MenuItemClicked && 'hello' === $event->id) {
        $native->dialog->message('Hello from the menu!');
    }

    http_response_code(204);

    return;
}

// The pages of the application, as before.
```

`AppBooted` comes first, before any page is served. Use it to set your menus, open your windows and migrate your database. [Lifecycle and events](lifecycle.md) lists every event.

## 5. Ship it

```bash
cd ..
nativella build hello
./dist/hello
```

`dist/hello` is one executable that carries the whole project. The build reinstalls the project's dependencies without the development ones, in a copy, so your working copy stays as it is. It never packs `dist/` itself, so building from the project directory works too.

On Linux, `nativella deb hello` makes a Debian package of it.

[Building a standalone app](building.md) says what goes in, and what the machine still needs.

## Where to go next

- [What runs where](platforms.md): which native API works on computers, which on phones.
- [Windows](windows.md), [Menus](menus.md), [Dialogs](dialogs.md): the native APIs, one page each.
- [Mobile](mobile.md): the same project as an Android or iOS application, with `nativella android` and `nativella ios`.
- [Database](database.md): keep data in SQLite, in the application's data directory.
- [Pages and JavaScript](javascript.md): native events in the browser, and context menus.
- The repository's demos: [Notes](../demos/symfony) with Symfony, [Tasks](../demos/laravel) with Laravel, [Snippets](../demos/vanilla) in plain PHP.
