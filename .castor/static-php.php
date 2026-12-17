<?php

namespace static_php;

use Castor\Attribute\AsOption;
use Castor\Attribute\AsTask;
use Symfony\Component\Process\ExecutableFinder;

use function Castor\capture;
use function Castor\context;
use function Castor\fs;
use function Castor\io;
use function Castor\variable;
use function docker\build as build_image;
use function docker\builder_path;
use function docker\builder_platform;
use function docker\run_in_builder;

/** static-php-cli, which builds PHP and the libraries it needs */
const SPC_VERSION = '3.0.1';

/**
 * The SHA-256 of the static-php-cli of each platform, as its release gives
 * them: `gh release view <SPC_VERSION> --repo crazywhalecc/static-php-cli
 * --json assets --jq '.assets[] | .name + " " + .digest'`.
 */
const SPC_SHA256 = [
    'linux-aarch64' => '9f1b71dcc4c9e163e61af52b55a2872403cc7d011426a7e3269ec8212c4fad25',
    'linux-x86_64' => '5997fa626bd625b48e677fce87e5be64183b53f3ac8cb3445c8fa187a47dbdc0',
    'macos-aarch64' => 'a69cdcfa0386dcc95e1899a9dcc35af5cb50ee520fc522f36886214efbdf4a47',
    'macos-x86_64' => '172cc20a4d24cb6a838d353394d8d514f278bf4a337e67692f10abb2f4bc04f2',
];

/**
 * The extensions Symfony, Laravel and Doctrine applications need, on the
 * desktop and on the phones (.castor/static-php-mobile.php, which says how to
 * build each one there). Keep in sync with docs/building.md and docs/mobile.md.
 */
const EXTENSIONS = 'bcmath,ctype,curl,dom,fileinfo,filter,iconv,intl,mbstring,opcache,openssl,pdo,pdo_sqlite,phar,session,simplexml,sodium,sqlite3,tokenizer,xml,xmlreader,xmlwriter,zip,zlib';

/**
 * The release of PHP, to its patch version: every platform builds this one,
 * and builds again when it changes. Raise it with each release of PHP, the
 * security ones first: see docs/development.md#the-version-of-php.
 */
const PHP_RELEASE = '8.6.0';

/**
 * The SHA-256 of php-<PHP_RELEASE>.tar.xz, as php.net gives it:
 * https://www.php.net/releases/index.php?json&version=<PHP_RELEASE>. Raise it
 * with PHP_RELEASE.
 */
const PHP_RELEASE_SHA256 = '5f84beaa3d763aee1e4feed99bf54ec692c383b322e25626807b589238c3a087';

/**
 * The release of SQLite: static-php-cli pins 3.45.2, from 2024, so every
 * platform builds this one instead, and builds again when it changes. Raise
 * it with each release of SQLite, with the two constants below: see
 * docs/development.md#the-version-of-sqlite.
 */
const SQLITE_RELEASE = '3.54.1';

/** The year of SQLITE_RELEASE: the directory of its archive on sqlite.org. */
const SQLITE_RELEASE_YEAR = '2026';

/**
 * The SHA3-256 of the archive of SQLITE_RELEASE (sqlite_archive()), as
 * https://www.sqlite.org/download.html gives it.
 */
const SQLITE_RELEASE_SHA3_256 = 'b6ced585c750916b1052667239a12c25a7ff34e7f06e1e6e01ecb0427657d9c4';

/**
 * The features of SQLite, on the desktop and on the phones: the extensions
 * that the configure script of SQLITE_RELEASE leaves out unless asked, and
 * the column metadata, which static-php-cli enables on the desktop for
 * pdo_sqlite.
 */
const SQLITE_OPTIONS = ['--enable-column-metadata', '--enable-fts4', '--enable-fts5', '--enable-geopoly', '--enable-rtree'];

/**
 * The options of the PHP build, on the desktop: --disable-opcache-jit leaves
 * out opcache's JIT (about 2 MB). PHP has it off by default
 * (opcache.jit=disable) and Nativella never turns it on. The phones' PHP has
 * no JIT either (.castor/static-php-mobile.php).
 */
const BUILD_OPTIONS = ['--disable-opcache-jit'];

/**
 * What the C compiler builds PHP and its libraries for, on the desktop:
 * 'speed' (-O3, the default of static-php-cli) or 'size' (-Os). With the
 * EXTENSIONS of the releases, 'size' makes nativella 6 MB smaller and PHP
 * about 15 % slower on code that keeps the processor busy. The phones' PHP
 * keeps its own flags (.castor/static-php-mobile.php).
 */
const OPTIMIZE_FOR = 'speed';

/**
 * The service that builds the static PHP and links it: Ubuntu 22.04, for an
 * old glibc.
 */
const SERVICE = 'static';

/**
 * The glibc of the static service: the Linux executables run on the
 * distributions with this one or a newer one. Keep in sync with the static
 * stage of infrastructure/docker/services/php/Dockerfile.
 */
const GLIBC_VERSION = '2.35';

/**
 * The newest symbol version of the libstdc++ of the static service (GCC 12):
 * the Linux executables need it for intl and ICU, which are C++, and run on
 * the distributions with this one or a newer one. Keep in sync with the
 * static stage of infrastructure/docker/services/php/Dockerfile.
 */
const GLIBCXX_VERSION = '3.4.30';

/**
 * PHP as a static library (embed SAPI), into static-php/buildroot/: lib/
 * with libphp.a and its dependencies, include/php/, bin/php-config. Linked
 * against it (nativella:build, and --static on the other tasks that build
 * the Rust crates), the nativella command and the executables it builds need no PHP on the
 * machine. In the static service, or on the host in the host context, as on
 * macOS.
 *
 * About 5 minutes, then nothing until the versions or the extensions change.
 * static-php-cli downloads the latest release of each library PHP links, but
 * SQLite, which SQLITE_RELEASE pins: the stamp of the build records them, and
 * --update-libraries builds again when one of them has a newer one, as the CI
 * asks on main and for a release.
 */
#[AsTask(namespace: 'static-php', description: 'Builds PHP as a static library, for executables that need no PHP on the machine')]
function build(
    #[AsOption(description: 'Build again, even if nothing changed')]
    bool $force = false,
    #[AsOption(description: 'Build again if a library PHP links has a newer release than the one it was built with')]
    bool $updateLibraries = false,
): void {
    io()->title('Building PHP '.PHP_RELEASE.' as a static library');

    // In the build, not in the cache of Castor: the CI caches the build
    $buildroot = variable('root_dir').'/static-php/buildroot';
    $stamp = "{$buildroot}/.nativella-build";
    $build = SPC_VERSION.' '.PHP_RELEASE.' sqlite-'.SQLITE_RELEASE.' '.implode(',', SQLITE_OPTIONS).' '.builder_platform().' '.EXTENSIONS.' '.implode(' ', BUILD_OPTIONS).' '.OPTIMIZE_FOR;
    if (str_starts_with(builder_platform(), 'linux-')) {
        $build .= ' gcc glibc '.GLIBC_VERSION.' icu-data-apart'.(\in_array(builder_platform(), \link_kit\PLATFORMS, true) ? ' link-kit' : '');
    }

    // A build of Nativella 0.2.0 or older lacks the licenses of what php-src
    // bundles: the third-party notices need them
    $notices = is_file("{$buildroot}/license/php-src/README.REDIST.BINS");

    $recorded = stamped_sources($stamp);
    $upToDate = !$force && $notices && is_file($stamp) && file_get_contents($stamp) === stamp($build, $recorded);
    if ($upToDate && $updateLibraries) {
        prepare();
        download_for_extensions(array_keys($recorded));
        $upToDate = downloaded_sources(array_keys($recorded)) === $recorded;
    }

    if ($upToDate) {
        io()->comment('Static PHP is up to date: --force builds it again.');
    } else {
        // static-php-cli keeps the libraries it finds built: they may have
        // been built for another glibc
        fs()->remove([$buildroot, variable('root_dir').'/static-php/source']);
        build_php();
        fs()->dumpFile($stamp, stamp($build, downloaded_sources(linked_sources())));
    }

    io()->success('Static PHP is ready in static-php/buildroot/.');
}

/**
 * For the keys of the Rust builds of the CI: cargo does not run the build
 * script of ext-php-rs again when PHP changes, and a build restored from
 * another branch links the bindings of its PHP. The builder has the same
 * branch (php_version, in castor.php), which qa:versions checks. A patch
 * release keeps the API of its branch.
 */
#[AsTask(namespace: 'static-php', name: 'branch', description: 'Prints the branch of the PHP that every platform builds, 8.6 for 8.6.0')]
function print_branch(): void
{
    io()->writeln(branch());
}

function branch(): string
{
    return implode('.', \array_slice(explode('.', PHP_RELEASE), 0, 2));
}

/**
 * The environment of a cargo command that links the static PHP, for the
 * commands of the static service (SERVICE): build() it first.
 *
 * @return array<string, string>
 */
function environment(): array
{
    $buildroot = builder_path('static-php/buildroot');

    return [
        // Apart from the builds linking the PHP of the system: cargo would
        // reuse the bindings generated for one with the other, and the
        // objects compiled against the glibc of the builder
        'CARGO_TARGET_DIR' => builder_path(context()['run_on_host'] ? 'target/static' : 'target/docker-static'),
        // ext-php-rs reads `php -i` and php-config. An embed-only build has
        // no php binary: the stand-in of mobile/php describes it from its
        // headers.
        'NATIVELLA_PHP_DIR' => $buildroot,
        // The runtime links every static library of lib/ (crates/runtime/build.rs)
        'NATIVELLA_PHP_LIB_DIR' => "{$buildroot}/lib",
        'PHP' => builder_path('mobile/php/php'),
        'PHP_CONFIG' => "{$buildroot}/bin/php-config",
    ];
}

/**
 * The environment of a cargo command that links the PHP of the system,
 * dynamically: none. The builder has that PHP; on the host, it must be
 * installed.
 *
 * @return array<string, string>
 */
function system_php_environment(): array
{
    if (context()['run_on_host'] && $missing = missing_system_php()) {
        throw new \RuntimeException(\sprintf("Linking the PHP of the system needs, on this machine (see docs/development.md#the-php-of-the-system):\n - %s\nOr link the static PHP instead: \"castor static-php:build\", then the same task with --static.", implode("\n - ", $missing)));
    }

    return [];
}

/**
 * What ext-php-rs needs to link the PHP of the system: php (`php -i`),
 * php-config, from PATH or from the PHP and PHP_CONFIG variables as it reads
 * them, and libphp next to the other libraries of that PHP.
 *
 * @return list<string> what is missing, and how to get it
 */
function missing_system_php(): array
{
    $finder = new ExecutableFinder();
    $missing = [];

    $php = getenv('PHP') ?: $finder->find('php');
    if (null === $php || !is_executable($php)) {
        $missing[] = 'The php command (php8.5-cli on Ubuntu), or PHP pointing to it.';
    }

    $phpConfig = getenv('PHP_CONFIG') ?: $finder->find('php-config');
    if (null === $phpConfig || !is_executable($phpConfig)) {
        $missing[] = 'The php-config command and the headers of PHP (php8.5-dev on Ubuntu), or PHP_CONFIG pointing to it.';

        return $missing;
    }

    $libDir = trim(capture([$phpConfig, '--prefix'])).'/lib';
    if (!is_file("{$libDir}/libphp.so") && !is_file("{$libDir}/libphp.dylib")) {
        $missing[] = \sprintf('libphp, PHP as a shared library, in %s (libphp8.5-embed on Ubuntu).', $libDir);
    }

    return $missing;
}

/**
 * On Linux, static-php-cli builds with the gcc of the static service, not
 * with zig, its default: against the glibc of the service, as the rest of the
 * application (WebKitGTK) is, and for the baseline of the architecture, not
 * for the processor of the build machine: the executables would stop with an
 * illegal instruction on an older one. gcc builds intl and ICU, which are
 * C++, against the libstdc++ that WebKitGTK loads too; zig would build them
 * against a libc++ of its own, which the linker of cargo does not have.
 *
 * SPC_TOOLCHAIN picks gcc, SPC_TARGET the glibc of the machine: without it,
 * static-php-cli targets musl, from its config/env.ini.
 *
 * @return array<string, string>
 */
function spc_environment(): array
{
    $environment = optimization_environment();
    if (!str_starts_with(builder_platform(), 'linux-')) {
        return $environment;
    }

    return [
        'SPC_TARGET' => 'native-native-gnu',
        'SPC_TOOLCHAIN' => 'StaticPHP\Toolchain\GccNativeToolchain',
        ...$environment,
    ];
}

/**
 * The compiler flags of OPTIMIZE_FOR. 'speed' sets none: static-php-cli keeps
 * its own. 'size' replaces them, through SPC_DEFAULT_CFLAGS and
 * SPC_DEFAULT_CXXFLAGS (its only way to change them), with a copy of the ones
 * in its config/env.ini, -Os instead of -O3. The macOS flags are untested.
 * Compare them with that file again when SPC_VERSION changes.
 *
 * @return array<string, string>
 */
function optimization_environment(): array
{
    $platform = builder_platform();
    $flags = match (OPTIMIZE_FOR) {
        'speed' => null,
        'size' => str_starts_with($platform, 'linux-')
            ? '-fPIC -Os -pipe -fno-plt -fno-semantic-interposition -fstack-clash-protection -fno-omit-frame-pointer -mno-omit-leaf-frame-pointer -ffunction-sections -fdata-sections -Wno-unused-command-line-argument'
            : \sprintf('--target=%s-apple-darwin -Os -fno-omit-frame-pointer -mno-omit-leaf-frame-pointer -ffunction-sections -fdata-sections', 'macos-aarch64' === $platform ? 'arm64' : 'x86_64'),
        default => throw new \LogicException(\sprintf('OPTIMIZE_FOR is "%s": it takes "speed" or "size".', OPTIMIZE_FOR)),
    };

    return null === $flags ? [] : ['SPC_DEFAULT_CFLAGS' => $flags, 'SPC_DEFAULT_CXXFLAGS' => $flags];
}

function build_php(): void
{
    $workDir = builder_path('static-php');
    $environment = spc_environment();

    prepare();
    run_in_builder(['./spc', 'doctor', '--auto-fix'], $workDir, $environment, SERVICE);
    download_for_extensions();
    if (downloaded_sqlite()) {
        configure_sqlite($workDir, $environment);
    }
    // It dumps the licenses of PHP and of the libraries it builds into
    // buildroot/license/, for the third-party notices (notices\desktop()).
    // Without downloading: download() checks what it downloads against the
    // versions we pin
    run_in_builder(['./spc', 'build:php-embed', EXTENSIONS, ...BUILD_OPTIONS, '--no-download'], $workDir, $environment, SERVICE);
    \notices\copy_bundled_licenses('static-php/source', 'static-php/buildroot/license', linked_sources());
    \notices\copy_php_src_licenses('static-php/source/php-src', 'static-php/buildroot/license/php-src');
    keep_icu_data_apart();
    if (\in_array(builder_platform(), \link_kit\PLATFORMS, true)) {
        \link_kit\describe_extensions();
    }
}

/**
 * On Linux, the nativella command of the releases links ICU without its
 * data, two fifths of its size, and carries the data apart: `nativella
 * build` then keeps only the languages of an application
 * (crates/nativella/src/icu_data.rs). ICU's build makes the library that
 * stands in for the data, its stub, next to the data file it ships: both go
 * to buildroot/icu/, for nativella:build.
 */
function keep_icu_data_apart(): void
{
    if (!str_starts_with(builder_platform(), 'linux-') || !\in_array('intl', explode(',', EXTENSIONS), true)) {
        return;
    }

    $source = variable('root_dir').'/static-php/source/icu/source';
    $data = glob("{$source}/data/in/icudt*l.dat") ?: [];
    if (1 !== \count($data)) {
        throw new \RuntimeException(\sprintf('ICU\'s sources hold %d data files in %s/data/in/, not one.', \count($data), $source));
    }

    fs()->copy("{$source}/stubdata/libicudata.a", icu_data_dir().'/libicudata_stub.a', overwriteNewerFiles: true);
    fs()->copy($data[0], icu_data_dir().'/'.basename($data[0]), overwriteNewerFiles: true);
}

/**
 * The data file of ICU in buildroot/icu/, null if this build links ICU's
 * data: on macOS, or without intl.
 */
function icu_data_file(): ?string
{
    return glob(icu_data_dir().'/icudt*l.dat')[0] ?? null;
}

/**
 * Where keep_icu_data_apart() puts ICU's data and its stub library.
 */
function icu_data_dir(): string
{
    return variable('root_dir').'/static-php/buildroot/icu';
}

/**
 * static-php-cli configures SQLite without the extensions of SQLITE_OPTIONS,
 * which its configure script, autosetup since SQLite 3.49, leaves out unless
 * asked. That script is a wrapper, which hands its arguments over: it now
 * adds these ones.
 *
 * static-php-cli keeps a source it finds extracted from the archive it
 * downloaded, so the build that follows configures this one.
 *
 * @param array<string, string> $environment
 */
function configure_sqlite(string $workDir, array $environment): void
{
    run_in_builder(['./spc', 'extract', 'sqlite', '--source-only'], $workDir, $environment, SERVICE);

    $configure = variable('root_dir').'/static-php/source/sqlite/configure';
    $contents = (string) file_get_contents($configure);
    $arguments = ' "$@"';
    if (1 !== substr_count($contents, $arguments)) {
        throw new \RuntimeException(\sprintf('%s does not hand its arguments over with %s any more: the configure script of SQLite changed, check how to give it %s.', $configure, trim($arguments), implode(' ', SQLITE_OPTIONS)));
    }

    fs()->dumpFile($configure, str_replace($arguments, $arguments.' '.implode(' ', SQLITE_OPTIONS), $contents));
}

/**
 * What static-php-cli runs in: the static service, built, and the tool.
 */
function prepare(): void
{
    if (!context()['run_on_host']) {
        build_image(service: SERVICE);
    }

    spc(SERVICE);
}

/**
 * Downloads the sources of PHP and of the libraries of EXTENSIONS.
 *
 * @param list<string> $refresh the sources to download again, in their latest release
 */
function download_for_extensions(array $refresh = []): void
{
    download(['./spc', 'download', '--for-extensions='.EXTENSIONS, '--without-suggests', '--prefer-binary'], builder_path('static-php'), spc_environment(), SERVICE, $refresh);
}

/**
 * The stamp of a build: what it was built from, then each source static-php-cli
 * downloaded for it, "<source> <archive> <hash>".
 *
 * @param array<string, string> $sources "<archive> <hash>" by source (downloaded_sources())
 */
function stamp(string $identity, array $sources): string
{
    $stamp = "{$identity}\n";
    foreach ($sources as $source => $archive) {
        $stamp .= "{$source} {$archive}\n";
    }

    return $stamp;
}

/**
 * The sources a stamp records: none for a build older than them, which
 * builds again.
 *
 * @return array<string, string> "<archive> <hash>" by source
 */
function stamped_sources(string $stamp): array
{
    $sources = [];
    foreach (\array_slice(is_file($stamp) ? file($stamp, \FILE_IGNORE_NEW_LINES) ?: [] : [], 1) as $line) {
        [$source, $archive] = explode(' ', $line, 2);
        $sources[$source] = $archive;
    }

    return $sources;
}

/**
 * The archive of each source, as static-php-cli downloaded it last, and its
 * hash, which tells two releases apart when the archive has the same name.
 *
 * @param list<string> $sources the names of static-php-cli
 *
 * @return array<string, string> "<archive> <hash>" by source, sorted
 */
function downloaded_sources(array $sources): array
{
    $archives = [];
    foreach ($sources as $source) {
        $entry = downloaded($source) ?? throw new \RuntimeException(\sprintf('static-php-cli downloaded no %s: see static-php/downloads/.cache.json.', $source));
        // A source cloned with Git has a directory, not an archive
        $archives[$source] = ($entry['filename'] ?? $entry['dirname']).' '.$entry['hash'];
    }
    ksort($archives);

    return $archives;
}

/**
 * What static-php-cli downloaded last of the source of $artifact, from its
 * cache.
 *
 * @return array{filename: string, hash: string}|array{dirname: string, hash: string}|null
 */
function downloaded(string $artifact): ?array
{
    $cache = variable('root_dir').'/static-php/downloads/.cache.json';
    if (!is_file($cache)) {
        return null;
    }

    return json_decode((string) file_get_contents($cache), true, flags: \JSON_THROW_ON_ERROR)[$artifact]['source'] ?? null;
}

/**
 * The sources of the libraries and of the extensions PHP links, php-src
 * aside, which PHP_RELEASE pins: from the manifest static-php-cli writes for
 * the build.
 *
 * @return list<string>
 */
function linked_sources(): array
{
    $sources = [];
    foreach (manifest()['packages'] as $package) {
        if (null !== $package['artifact'] && 'php-src' !== $package['artifact'] && \in_array($package['type'], ['library', 'php-extension', 'target'], true)) {
            $sources[] = $package['artifact'];
        }
    }

    return array_values(array_unique($sources));
}

/**
 * The manifest static-php-cli writes for the build of static-php/buildroot/:
 * the packages it built, and the extensions of PHP.
 *
 * @return array{packages: list<array{name: string, type: string, artifact: ?string}>, targets: array{php: array{extensions: array{static: list<string>}}}}
 */
function manifest(): array
{
    return json_decode((string) file_get_contents(variable('root_dir').'/static-php/buildroot/build-manifest.json'), true, flags: \JSON_THROW_ON_ERROR);
}

/**
 * Runs `spc download`, for the sources of PHP_RELEASE and of SQLITE_RELEASE,
 * into static-php/downloads/. static-php-cli keeps the sources it downloaded
 * already, whatever the version asked: those of another version of PHP are
 * downloaded again, and SQLite, from a URL of ours, each time it is among the
 * sources.
 *
 * @param list<string>          $command     spc download and its arguments, but --with-php and --custom-url
 * @param array<string, string> $environment
 * @param list<string>          $refresh     the sources to download again, in their latest release
 */
function download(array $command, string $workDir, array $environment = [], ?string $service = null, array $refresh = []): void
{
    $source = 'php-'.PHP_RELEASE.'.tar.xz';

    $command[] = '--with-php='.PHP_RELEASE;
    $command[] = \sprintf('--custom-url=sqlite:https://www.sqlite.org/%s/%s', SQLITE_RELEASE_YEAR, sqlite_archive());
    if (null !== downloaded_archive('php-src') && $source !== downloaded_archive('php-src')) {
        $refresh[] = 'php-src';
    }
    if ([] !== $refresh) {
        $command[] = '--ignore-cache='.implode(',', $refresh);
    }

    // It asks the GitHub API where some sources are: a token raises its rate
    // limit. Given to this command only, not to the builds
    $token = getenv('GITHUB_TOKEN');
    if (false !== $token && '' !== $token) {
        $environment['GITHUB_TOKEN'] = $token;
    }

    run_in_builder($command, $workDir, $environment, $service);

    if ($source !== downloaded_archive('php-src')) {
        throw new \RuntimeException(\sprintf('static-php-cli downloaded %s, not %s: see static-php/downloads/.cache.json.', downloaded_archive('php-src') ?? 'no PHP', $source));
    }

    $sha256 = hash_file('sha256', variable('root_dir')."/static-php/downloads/{$source}");
    if (PHP_RELEASE_SHA256 !== $sha256) {
        throw new \RuntimeException(\sprintf('static-php/downloads/%s has the SHA-256 %s, not the %s of PHP_RELEASE_SHA256.', $source, $sha256, PHP_RELEASE_SHA256));
    }

    if (downloaded_sqlite()) {
        $sha3 = hash_file('sha3-256', variable('root_dir').'/static-php/downloads/'.sqlite_archive());
        if (SQLITE_RELEASE_SHA3_256 !== $sha3) {
            throw new \RuntimeException(\sprintf('static-php/downloads/%s has the SHA3-256 %s, not the %s of SQLITE_RELEASE_SHA3_256.', sqlite_archive(), $sha3, SQLITE_RELEASE_SHA3_256));
        }
    }
}

/**
 * The archive of SQLITE_RELEASE, as sqlite.org names it:
 * sqlite-autoconf-3540100.tar.gz for 3.54.1.
 */
function sqlite_archive(): string
{
    return vsprintf('sqlite-autoconf-%d%02d%02d00.tar.gz', explode('.', SQLITE_RELEASE));
}

/**
 * Whether static-php-cli downloaded SQLITE_RELEASE, from its cache: only when
 * an extension of EXTENSIONS needs SQLite.
 */
function downloaded_sqlite(): bool
{
    return sqlite_archive() === downloaded_archive('sqlite');
}

/**
 * The archive of $source that static-php-cli downloaded last, from its
 * cache: php.net names the one of PHP after its version, php-8.5.12.tar.xz.
 */
function downloaded_archive(string $source): ?string
{
    return downloaded($source)['filename'] ?? null;
}

/**
 * static-php-cli, for the platform of the builder, downloaded once.
 *
 * @param ?string $service the service that unpacks it: the builder by default
 *
 * @return string from the root of the repository
 */
function spc(?string $service = null): string
{
    $dir = variable('root_dir').'/static-php';
    // The version of the static-php/spc there, which SPC_VERSION may have
    // left behind
    $version = "{$dir}/spc.version";

    if (!is_file("{$dir}/spc") || !is_file($version) || SPC_VERSION !== file_get_contents($version)) {
        $platform = builder_platform();
        $sha256 = SPC_SHA256[$platform] ?? throw new \RuntimeException(\sprintf('static-php-cli has no build for %s.', $platform));
        \download\verified(\sprintf('https://github.com/crazywhalecc/static-php-cli/releases/download/%s/spc-%s.tar.gz', SPC_VERSION, $platform), "{$dir}/spc.tar.gz", $sha256);
        run_in_builder(['tar', 'xzf', 'spc.tar.gz'], builder_path('static-php'), service: $service);
        fs()->remove("{$dir}/spc.tar.gz");
        fs()->dumpFile($version, SPC_VERSION);
    }

    return 'static-php/spc';
}
