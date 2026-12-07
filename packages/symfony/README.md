# Nativella for Symfony

Runs a Symfony application as a desktop or mobile application with [Nativella](https://nativella.dev/). The
bundle registers the native APIs as services, dispatches native events through the event dispatcher, migrates the
database when the application starts, and adds a Nativella panel to the profiler.

```bash
composer require nativella/symfony-bundle
```

It needs PHP 8.4 or later, and Symfony 7.4 or 8. There is no Flex recipe yet, so enable the bundle yourself.

```php
// config/bundles.php
return [
    // ...
    Nativella\Symfony\NativellaBundle::class => ['all' => true],
];
```

The application runs with the `nativella` command. See [Installation](https://nativella.dev/docs/installation/)
and [Symfony](https://nativella.dev/docs/symfony/).

## Contributing

This bundle is developed in [`packages/symfony`](https://github.com/lyrixx/nativella/tree/main/packages/symfony) of the
[Nativella repository](https://github.com/lyrixx/nativella);
[lyrixx/nativella-symfony-bundle](https://github.com/lyrixx/nativella-symfony-bundle) is a read-only copy of it. Report
issues and send pull requests to the Nativella repository.

## License

MIT, see [LICENSE](LICENSE).
