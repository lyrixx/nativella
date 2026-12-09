# Downloads

A link or a form that answers with a file to save works as in a browser. Nativella asks the user where to save the file, and the page stays as it is. There is nothing to call, so a web application's export keeps working.

```php
header('Content-Type: text/csv');
header('Content-Disposition: attachment; filename="notes.csv"');

echo $csv;
```

Symfony's `$this->file()`, `BinaryFileResponse` and `HeaderUtils::makeDisposition()` send the same header. So do Laravel's `response()->download()` and `response()->streamDownload()`.

## What downloads

- An attachment, meaning a response with `Content-Disposition: attachment` to a link or a form.
- A link with a `download` attribute, to a page or a file of the application: `<a href="/notes/export" download>`. The response downloads, attachment or not.
- A file the page makes itself, with a `blob:` or a `data:` URL in a link with a `download` attribute, as the JavaScript libraries that export a table or a chart do. On Linux, this stops working once the first window is closed. See [Limitations](limitations.md#linux).

A `fetch()` or an XHR gets the response as it is, attachment or not, as in a browser. The script decides what to do with it.

A response that is not a success (a `404` or a `500`) is shown as any other, not saved.

## The dialog

The save dialog opens in the user's downloads directory. It suggests a file name, taken from the first of these that exists:

1. the link's `download` attribute, when it has a value;
2. the `filename*` of `Content-Disposition`, in UTF-8 (`filename*=UTF-8''r%C3%A9sum%C3%A9.pdf`), then its `filename`;
3. the last segment of the URL: `report.pdf` for `/files/report.pdf`.

Only the name counts, so a path in it (`../../.bashrc`) is cut to what follows the last `/` or `\`. The user can rename the file, and pick another directory.

Once the file is saved, PHP and the pages get `window.downloaded`, with the `window` label and the file's absolute `path`. PHP gets a `Nativella\Event\WindowDownloaded`, and the pages a `nativella:window.downloaded` DOM event. Nothing happens when the user cancels.

```php
use Nativella\Event\WindowDownloaded;
use Symfony\Component\EventDispatcher\Attribute\AsEventListener;

#[AsEventListener]
public function __invoke(WindowDownloaded $event): void
{
    $this->notification->send('Export saved', basename($event->path));
}
```

This is a Symfony listener. [Lifecycle and events](lifecycle.md#handling-events) says how the other integrations route events.

To write a file PHP already holds without a link, call [`Dialog::saveFile()`](dialogs.md) and write it yourself.

## Platforms

Downloads are tested on Linux and macOS. On macOS, the dialog starts in the last directory the user saved to rather than in the downloads directory, for the reason [Dialogs](dialogs.md) gives.

Windows goes through the same code, untested. Phones do not save downloads yet.
