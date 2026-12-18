<?php

namespace notices;

use static_php\mobile\Target;

use function Castor\context;
use function Castor\finder;
use function Castor\fs;
use function Castor\run;
use function Castor\variable;
use function docker\builder_path;
use function docker\builder_platform;
use function docker\docker_compose_run;
use function docker\run_in_builder;
use function static_php\stamped_sources;

/**
 * The third-party notices: the copyright notices and the licenses of what
 * the executables and the templates contain, gathered at each build from
 * what it uses. One file per platform: the nativella command embeds it (see
 * crates/nativella/build.rs), `nativella build` writes it next to the
 * applications, the template APK carries it as an asset, the library of the
 * iOS template apps embeds it as the nativella command does.
 */
const FILE = 'THIRD_PARTY_NOTICES.txt';

/** cargo-about, which gathers the licenses of the Rust crates: tools/cargo-about/ */
const CARGO_ABOUT_VERSION = '0.9.3';

/**
 * The SHA-256 of the cargo-about of each target, as its release gives them,
 * in its .sha256 files.
 */
const CARGO_ABOUT_SHA256 = [
    'aarch64-apple-darwin' => '45520df8680978a6e7c4023ace0e3f311c73efc208cd68e5a7f4ed4822fa0349',
    'aarch64-unknown-linux-musl' => 'eb4d9ff6ebd2518152a8308729431a04b3836e71d2bd5ead7aea69f91a71162e',
    'x86_64-unknown-linux-musl' => '3ad1e94ea1e63d69d1961f4fb15ccbbe9575d906111f96d2cb4dce6df48f71b4',
];

/**
 * The notices of the nativella command and of the executables it builds, for
 * the platform of the builder: the Rust crates, and the static PHP of
 * "castor static-php:build" with the libraries it links, unless they link the
 * PHP of the system.
 *
 * @return string the file, from the root of the repository
 */
function desktop(bool $staticPhp): string
{
    $platform = builder_platform();

    $sections = [];
    $lgpl = null;
    if ($staticPhp) {
        $buildroot = 'static-php/buildroot';
        $version = php_version("{$buildroot}/include/php/main/php_version.h");
        $sections = php_parts($version, "{$buildroot}/license", 'PHP is built by static-php-cli, https://github.com/crazywhalecc/static-php-cli, and linked with the libraries below.');

        $lgpl = lgpl_parts($version, \static_php\manifest()['targets']['php']['extensions']['static'], libiconv_source($buildroot), '`nativella build`');
    }
    $rust = rust_section(target_triple($platform));
    $sections[] = ['title' => $rust['title'], 'parts' => [['text' => $rust['text']]]];

    $intro = 'The nativella command, and every application it builds, contain the software below, '
        .'linked statically, under the licenses below. '
        .($staticPhp
            ? 'The libraries of the system they load, such as glibc, libstdc++ and WebKitGTK on Linux, or the frameworks of macOS, are not part of them.'
            : 'They load the PHP of the system, and its libraries, which are not part of them, as the other libraries of the system.');

    if ($staticPhp) {
        $linkedIntro = 'This application, which `nativella build` linked with only the PHP extensions it names, '
            .'contains the software below, linked statically, under the licenses below. '
            .'The libraries of the system it loads, such as glibc, libstdc++ and WebKitGTK, are not part of it.';
        fs()->dumpFile(variable('root_dir').'/'.link_kit_file($platform), json_encode([
            'head' => head($platform, $linkedIntro, true),
            'lgpl' => $lgpl,
            'sections' => $sections,
        ], \JSON_PRETTY_PRINT | \JSON_UNESCAPED_SLASHES | \JSON_UNESCAPED_UNICODE | \JSON_THROW_ON_ERROR)."\n");
    }

    return write("target/nativella/notices/THIRD_PARTY_NOTICES-{$platform}.txt", $platform, $intro, $staticPhp, render_lgpl($lgpl), flatten($sections));
}

/**
 * The notices of the applications that `nativella build` links with only
 * their extensions, as parts, which desktop() writes for the link kit of
 * $platform (.castor/link-kit.php): each part names the extension, or the
 * source of the library, it comes with, and an application keeps the parts
 * of what it links (crates/nativella/src/link_kit.rs, which lays them out as
 * write() does).
 *
 * @return string the file, from the root of the repository
 */
function link_kit_file(string $platform): string
{
    return "target/nativella/notices/link-kit-{$platform}.json";
}

/**
 * The notices of the template APK, and so of every Android application made
 * of it: the Rust crates of the application library, the PHP of the phone
 * with the libraries it links, and the Java and Kotlin libraries of the
 * Android project.
 *
 * @param string       $php           the buildroot of the PHP of the phone, from the root of the repository (static_php\mobile\build())
 * @param list<string> $features      the features of the nativella crate the template has
 * @param list<string> $javaLibraries "<group>:<artifact>:<version>" (see gradle_libraries())
 *
 * @return string the file, from the root of the repository
 */
function android(Target $target, string $php, array $features, array $javaLibraries): string
{
    $version = php_version("{$php}/include/php/main/php_version.h");
    $sections = php_sections($version, "{$php}/license", 'PHP is built by Nativella for the phone, from the sources static-php-cli downloads for the desktop, with the features it builds them with there (.castor/static-php-mobile.php), and linked with the libraries below.');
    $rust = rust_section($target->host, $features);
    $sections[] = $rust;
    $sections[] = java_section($javaLibraries, str_contains($rust['text'], "\n--- Apache License 2.0: "));

    $lgpl = lgpl_of($version, $php, '`nativella android`');

    $intro = 'The template APK of `nativella android`, and every application made of it, contain the software below, '
        .'under the licenses below. The libraries of Android they load, such as its WebView, are not part of them.';

    return write("target/nativella/notices/THIRD_PARTY_NOTICES-{$target->name}.txt", $target->name, $intro, true, $lgpl, $sections);
}

/**
 * The notices of a template app of iOS, and so of every app made of it: the
 * Rust crates of the library, and the PHP of the phone with the libraries it
 * links. The Swift code of Tauri and of its plugins comes with their crates.
 *
 * @param string       $rustTarget the target of Rust: aarch64-apple-ios, or aarch64-apple-ios-sim
 * @param string       $php        the buildroot of the PHP of the phone, from the root of the repository (static_php\mobile\build())
 * @param list<string> $features   the features of the nativella crate the template has
 *
 * @return string the file, from the root of the repository
 */
function ios(Target $target, string $rustTarget, string $php, array $features): string
{
    $version = php_version("{$php}/include/php/main/php_version.h");
    $sections = php_sections($version, "{$php}/license", 'PHP is built by Nativella for the phone, from the sources static-php-cli downloads for the desktop, with the features it builds them with there (.castor/static-php-mobile.php), and linked with the libraries below.');
    $sections[] = rust_section($rustTarget, $features);

    $intro = 'The template app of `nativella ios`, and every app made of it, contain the software below, '
        .'under the licenses below. The frameworks of iOS they load, such as WebKit, are not part of them.';

    return write("target/nativella/notices/THIRD_PARTY_NOTICES-{$target->name}.txt", $target->name, $intro, true, lgpl_of($version, $php, '`nativella ios`'), $sections);
}

/**
 * The code under the GNU LGPL 2.1 that the PHP of a phone links, from its
 * build (lgpl()).
 *
 * @param string $php    the buildroot of the PHP of the phone, from the root of the repository
 * @param string $repack the command that packs an application again
 */
function lgpl_of(string $version, string $php, string $repack): string
{
    // The extensions of the build, from its configure command
    preg_match_all("{'--(?:enable|with)-([\\w-]+)}", (string) file_get_contents(variable('root_dir')."/{$php}/include/php/main/build-defs.h"), $matches);

    return lgpl($version, $matches[1], libiconv_source($php), $repack);
}

/**
 * The libraries of php-src under the GNU LGPL 2.1, by the extension that
 * brings them: its README.REDIST.BINS.
 */
const PHP_LGPL_LIBRARIES = [
    'bcmath' => 'libbcmath',
    'mbstring' => 'libmbfl',
];

/**
 * The code under the GNU LGPL 2.1 that PHP links statically, with the source
 * of each, and how to link it again, which the LGPL asks to make possible.
 *
 * @param list<string> $extensions the extensions of PHP
 * @param string       $iconv      GNU libiconv and its source, '' when PHP links none
 * @param string       $repack     the command that packs an application again
 */
function lgpl(string $phpVersion, array $extensions, string $iconv, string $repack): string
{
    return render_lgpl(lgpl_parts($phpVersion, $extensions, $iconv, $repack));
}

/**
 * What lgpl() says, in parts: each component names the extension, or the
 * source of the library, it comes with. Null when PHP links no such code.
 *
 * @param list<string> $extensions the extensions of PHP
 * @param string       $iconv      GNU libiconv and its source, '' when PHP links none
 * @param string       $repack     the command that packs an application again
 *
 * @return array{intro: string, components: list<array{text: string, extension?: string, source?: string}>, outro: string}|null
 */
function lgpl_parts(string $phpVersion, array $extensions, string $iconv, string $repack): ?array
{
    $components = [];
    foreach (PHP_LGPL_LIBRARIES as $extension => $library) {
        if (\in_array($extension, $extensions, true)) {
            $components[] = ['text' => bullet(\sprintf('%s, in PHP %s: https://www.php.net/distributions/php-%2$s.tar.xz', $library, $phpVersion)), 'extension' => $extension];
        }
    }
    if ('' !== $iconv) {
        $components[] = ['text' => bullet($iconv), 'source' => 'libiconv'];
    }

    if ([] === $components) {
        return null;
    }

    return [
        'intro' => "Under the GNU Lesser General Public License 2.1, linked statically, from\nthese sources:\n",
        'components' => $components,
        // Broken by hand: wordwrap() would split the command
        'outro' => \sprintf("To link them again: Nativella builds from its sources,\n%s (see docs/development.md), and\n%s packs an application again.\n", workspace_package('repository'), $repack),
    ];
}

/**
 * @param array{intro: string, components: list<array{text: string}>, outro: string}|null $lgpl
 */
function render_lgpl(?array $lgpl): string
{
    if (null === $lgpl) {
        return '';
    }

    return $lgpl['intro'].implode('', array_column($lgpl['components'], 'text')).$lgpl['outro'];
}

/**
 * An item of a list, wrapped.
 */
function bullet(string $text): string
{
    return wordwrap("- {$text}", 79, "\n  ")."\n";
}

/**
 * GNU libiconv and where its source is, when the build of PHP in $buildroot
 * links it: the archive its stamp records, which static-php-cli downloads
 * from there (config/pkg/lib/libiconv.yml). '' otherwise.
 */
function libiconv_source(string $buildroot): string
{
    $archive = stamped_sources(variable('root_dir')."/{$buildroot}/.nativella-build")['libiconv'] ?? null;
    if (null === $archive) {
        return '';
    }

    return \sprintf('GNU libiconv: https://ftp.gnu.org/gnu/libiconv/%s', strtok($archive, ' '));
}

/**
 * Copies the license files of php-src that its LICENSE leaves out, next to
 * the license files static-php-cli writes: README.REDIST.BINS, on the
 * libraries php-src bundles, and the files it refers to.
 */
function copy_php_src_licenses(string $phpSrc, string $to): void
{
    $root = variable('root_dir');
    $redist = (string) file_get_contents("{$root}/{$phpSrc}/README.REDIST.BINS");

    fs()->remove("{$root}/{$to}");
    fs()->copy("{$root}/{$phpSrc}/README.REDIST.BINS", "{$root}/{$to}/README.REDIST.BINS");

    preg_match_all('{\bsee (\S+/(?:LICENSE|COPYING)\S*)}', $redist, $matches);
    foreach (array_unique($matches[1]) as $path) {
        // uriparser's COPYING is named after its license, COPYING.BSD-3-Clause
        $files = glob("{$root}/{$phpSrc}/{$path}*") ?: [];
        if ([] === $files) {
            throw new \RuntimeException(\sprintf('php-src has no %s, which its README.REDIST.BINS refers to.', $path));
        }

        foreach ($files as $file) {
            fs()->copy($file, "{$root}/{$to}/".substr($file, \strlen("{$root}/{$phpSrc}/")));
        }
    }
}

/**
 * The license files static-php-cli 3.0.1 does not write: those of the
 * sources whose license it bundles (@/zlib.txt…), as its release binary
 * looks for them in the wrong place: https://github.com/crazywhalecc/static-php-cli/issues/1345.
 * Their sources have them too, newer, but SQLite, whose blessing heads
 * sqlite3.h. Nothing to do once it finds them.
 */
const BUNDLED_LICENSES = ['icu' => 'LICENSE', 'sqlite' => 'sqlite3.h', 'zlib' => 'LICENSE'];

/**
 * Writes into $to the license files of BUNDLED_LICENSES that static-php-cli did
 * not write, from the sources extracted in $sources. Only the ones PHP links
 * ($linked) get one: the desktop build extracts SQLite whenever static-php-cli
 * downloaded it, even when no extension of this build needs it.
 *
 * @param list<string> $linked the sources PHP links
 */
function copy_bundled_licenses(string $sources, string $to, array $linked): void
{
    $root = variable('root_dir');

    foreach (BUNDLED_LICENSES as $source => $file) {
        $license = "{$root}/{$to}/{$source}_LICENSE.txt";
        if (!\in_array($source, $linked, true) || is_file($license) || !is_dir("{$root}/{$sources}/{$source}")) {
            continue;
        }

        $text = (string) file_get_contents("{$root}/{$sources}/{$source}/{$file}");
        if ('sqlite' === $source) {
            if (!preg_match('{^\*\* (The author disclaims copyright.+?never taking more than you give\.)$}ms', $text, $matches)) {
                throw new \RuntimeException(\sprintf('%s/sqlite/sqlite3.h does not start with the blessing of SQLite any more.', $sources));
            }
            $text = preg_replace('{^\*\* ?}m', '', $matches[1])."\n";
        }

        fs()->dumpFile($license, $text);
    }
}

/**
 * The Java and Kotlin libraries an Android build packages: the runtime
 * classpath of a variant of the application, as Gradle resolves it.
 *
 * @param array<string, string> $environment of the Gradle build
 *
 * @return list<string> "<group>:<artifact>:<version>", sorted
 */
function gradle_libraries(string $project, string $configuration, array $environment, ?string $service): array
{
    $c = context()->withQuiet()->withData(['docker_compose_run_environment' => $environment], recursive: false);
    $process = docker_compose_run(['./gradlew', '-q', ':app:dependencies', '--configuration', $configuration], $c, $service, workDir: builder_path($project));
    if (!$process->isSuccessful()) {
        throw new \RuntimeException(\sprintf("Gradle could not list the dependencies of %s:\n%s", $project, $process->getErrorOutput()));
    }

    $libraries = [];
    foreach (explode("\n", $process->getOutput()) as $line) {
        // "+--- androidx.webkit:webkit:1.14.0", "\--- org.jetbrains:annotations:13.0 -> 23.0.0 (*)",
        // "+--- androidx.lifecycle:lifecycle-runtime -> 2.10.0", with the version Gradle resolved:
        // not "project :tauri-android", nor the constraints (c), nor what was not resolved (n)
        if (preg_match('{--- ([\w.\-]+):([\w.\-]+)(?::[\w.\-]+ -> |:| -> )([\w.\-]+)( \([cn]\))?}', $line, $match) && !isset($match[4])) {
            $libraries[] = "{$match[1]}:{$match[2]}:{$match[3]}";
        }
    }
    $libraries = array_values(array_unique($libraries));
    sort($libraries);

    if ([] === $libraries) {
        throw new \RuntimeException(\sprintf("Gradle listed no dependency of %s:\n%s", $project, $process->getOutput()));
    }

    return $libraries;
}

/**
 * cargo-about, for the platform of the builder, in tools/cargo-about/bin/.
 *
 * @return string from the root of the repository
 */
function cargo_about(): string
{
    $target = match (builder_platform()) {
        'linux-aarch64' => 'aarch64-unknown-linux-musl',
        'linux-x86_64' => 'x86_64-unknown-linux-musl',
        'macos-aarch64' => 'aarch64-apple-darwin',
        default => throw new \RuntimeException(\sprintf('cargo-about has no build for %s.', builder_platform())),
    };
    $binary = 'tools/cargo-about/bin/cargo-about-'.CARGO_ABOUT_VERSION;
    $root = variable('root_dir');

    if (!is_file("{$root}/{$binary}")) {
        $archive = "{$root}/tools/cargo-about/bin/cargo-about.tar.gz";
        \download\verified(\sprintf('https://github.com/EmbarkStudios/cargo-about/releases/download/%1$s/cargo-about-%1$s-%2$s.tar.gz', CARGO_ABOUT_VERSION, $target), $archive, CARGO_ABOUT_SHA256[$target]);
        run(['tar', 'xzf', $archive, '-C', \dirname($archive), '--strip-components=1', \sprintf('cargo-about-%s-%s/cargo-about', CARGO_ABOUT_VERSION, $target)], context: context()->withQuiet());
        fs()->rename(\dirname($archive).'/cargo-about', "{$root}/{$binary}");
        fs()->remove($archive);
    }

    return $binary;
}

/**
 * The Rust crates the nativella crate is built with for $target, and their
 * licenses, by cargo-about (tools/cargo-about/about.toml): not the build
 * dependencies, which build scripts use and the build leaves out.
 *
 * @param list<string> $features
 *
 * @return array{title: string, text: string}
 */
function rust_section(string $target, array $features = []): array
{
    $json = "target/nativella/notices/rust-{$target}.json";
    fs()->mkdir(\dirname(variable('root_dir')."/{$json}"));

    // cargo-about reads the licenses from the sources of the crates,
    // offline, for the same notices on every machine
    run_in_builder(['cargo', 'fetch', '--locked']);
    run_in_builder([
        builder_path(cargo_about()), 'generate', '--format', 'json', '--frozen', '--fail',
        '--config', builder_path('tools/cargo-about/about.toml'),
        '--manifest-path', builder_path('crates/nativella/Cargo.toml'),
        '--target', $target,
        ...([] === $features ? [] : ['--features', implode(' ', $features)]),
        '--output-file', builder_path($json),
    ]);

    /** @var array{licenses: list<array{name: string, text: string, used_by: list<array{crate: array{name: string, version: string}}>}>} $about */
    $about = json_decode((string) file_get_contents(variable('root_dir')."/{$json}"), true, flags: \JSON_THROW_ON_ERROR);

    $text = "The source code of each crate is on https://crates.io, in the version given.\n"
        ."The standard library of Rust is linked in too: MIT or Apache-2.0, see\nhttps://github.com/rust-lang/rust/blob/master/COPYRIGHT.\n";
    foreach ($about['licenses'] as $license) {
        $crates = array_map(static fn (array $use): string => "{$use['crate']['name']} {$use['crate']['version']}", $license['used_by']);
        $text .= heading("{$license['name']}: ".implode(', ', $crates)).trim($license['text'])."\n";
    }

    return ['title' => 'The Rust crates', 'text' => $text];
}

/**
 * PHP, then the libraries it links, from the license files that
 * static-php-cli dumped in $licenses: <source>_LICENSE.txt, or
 * <source>_LICENSE_<index>.txt for a source with several, the license of
 * php-src being php-src_LICENSE.txt, and php-src/ with the licenses of what
 * php-src bundles (copy_php_src_licenses()).
 *
 * @param string $builtBy how PHP is built, and from what
 *
 * @return list<array{title: string, text: string}>
 */
function php_sections(string $version, string $licenses, string $builtBy): array
{
    return flatten(php_parts($version, $licenses, $builtBy));
}

/**
 * What php_sections() says, in parts: the license of PHP, and of a library,
 * names its source, or the extension it comes with for an extension of its
 * own (ext-zip), and one that php-src bundles in the directory of an
 * extension, that extension.
 *
 * @return list<array{title: string, parts: list<array{text: string, extension?: string, source?: string}>}>
 */
function php_parts(string $version, string $licenses, string $builtBy): array
{
    $root = variable('root_dir');
    // The archive of each library, with its version: static-php-cli takes
    // the latest release of most of them on the day of the build
    $sources = stamped_sources("{$root}/".\dirname($licenses).'/.nativella-build');
    $php = '';
    $libraries = [];
    $licensed = [];

    foreach (finder()->in("{$root}/{$licenses}")->files()->depth(0)->name('*.txt')->sortByName() as $file) {
        if (!preg_match('{^(.+)_LICENSE(?:_\d+)?\.txt$}', $file->getFilename(), $matches)) {
            throw new \RuntimeException(\sprintf('%s is not a license file of static-php-cli.', $file->getPathname()));
        }

        $text = trim($file->getContents())."\n";
        $source = $matches[1];
        if ('php-src' === $source) {
            $php .= $text;
            continue;
        }

        $name = str_starts_with($source, 'ext-') ? \sprintf('The %s extension of PHP', substr($source, 4)) : $source;
        $archive = $sources[$source] ?? throw new \RuntimeException(\sprintf('The stamp of %s records no source of %s: build PHP again.', \dirname($licenses), $source));
        $libraries[] = ['text' => heading("{$name}, from ".strtok($archive, ' ')).$text]
            + (str_starts_with($source, 'ext-') ? ['extension' => substr($source, 4)] : ['source' => $source]);
        $licensed[] = $source;
    }

    if ($unlicensed = array_diff(array_keys($sources), $licensed)) {
        throw new \RuntimeException(\sprintf('%s has no license of %s, which PHP links: see BUNDLED_LICENSES in %s.', $licenses, implode(', ', $unlicensed), __FILE__));
    }

    if ('' === $php) {
        throw new \RuntimeException(\sprintf('%s has no license of php-src (php-src_LICENSE.txt).', $licenses));
    }

    $bundled = [];
    foreach (finder()->in("{$root}/{$licenses}/php-src")->files()->sortByName() as $file) {
        $part = ['text' => heading("php-src/{$file->getRelativePathname()}").trim($file->getContents())."\n"];
        if (preg_match('{^ext/([^/]+)/}', $file->getRelativePathname(), $matches)) {
            $part['extension'] = $matches[1];
        }
        $bundled[] = $part;
    }

    return [
        ['title' => "PHP {$version}", 'parts' => [
            ['text' => $php, 'source' => 'php-src'],
            ['text' => "\nphp-src bundles the libraries below: its README.REDIST.BINS lists them,\nwith the files it refers to.\n"],
            ...$bundled,
        ]],
        ['title' => 'The libraries of PHP', 'parts' => [['text' => wordwrap($builtBy, 79)."\n"], ...$libraries]],
    ];
}

/**
 * The sections of parts, as one text each.
 *
 * @param list<array{title: string, parts: list<array{text: string}>}> $sections
 *
 * @return list<array{title: string, text: string}>
 */
function flatten(array $sections): array
{
    return array_map(static fn (array $section): array => ['title' => $section['title'], 'text' => implode('', array_column($section['parts'], 'text'))], $sections);
}

/**
 * The Java and Kotlin libraries, with the licenses their POM declares, from
 * the cache of Gradle.
 *
 * @param list<string> $libraries "<group>:<artifact>:<version>"
 *
 * @return array{title: string, text: string}
 */
function java_section(array $libraries, bool $apacheTextAbove): array
{
    $cache = (context()['run_on_host'] ? (getenv('GRADLE_USER_HOME') ?: getenv('HOME').'/.gradle') : variable('root_dir').'/.home/.gradle').'/caches/modules-2/files-2.1';

    $intro = 'The Android project of Tauri, and its plugins, use the libraries below, from the Maven repositories '
        .'of Google and Maven Central, under the licenses their POM declares, or the one of their parent POM'
        .($apacheTextAbove ? ': the text of the Apache License 2.0 is above, with the Rust crates.' : '.');
    $text = wordwrap($intro, 79)."\n\n";

    foreach ($libraries as $library) {
        [$group, $artifact, $version] = explode(':', $library, 3);
        $licenses = pom_licenses($cache, $group, $artifact, $version);
        if ([] === $licenses) {
            throw new \RuntimeException(\sprintf('%s declares no license in its POM, nor in its parent POM, in %s: the notices cannot say under which one the template ships it.', $library, $cache));
        }

        $text .= "{$library}: ".implode('; ', $licenses)."\n";
    }

    return ['title' => 'The Java and Kotlin libraries', 'text' => $text];
}

/**
 * The licenses the POM of a library declares, or its parent POM, from the
 * cache of Gradle.
 *
 * @return list<string> "<name> (<url>)"
 */
function pom_licenses(string $cache, string $group, string $artifact, string $version): array
{
    $poms = glob("{$cache}/{$group}/{$artifact}/{$version}/*/{$artifact}-{$version}.pom") ?: [];
    if ([] === $poms) {
        return [];
    }

    $document = new \DOMDocument();
    if (!@$document->load($poms[0])) {
        throw new \RuntimeException(\sprintf('%s is not valid XML.', $poms[0]));
    }

    // A POM has <license> elements in <licenses> only
    $licenses = [];
    foreach ($document->getElementsByTagName('license') as $license) {
        $name = trim($license->getElementsByTagName('name')->item(0)->textContent ?? '');
        $url = trim($license->getElementsByTagName('url')->item(0)->textContent ?? '');
        $licenses[] = '' === $url ? $name : "{$name} ({$url})";
    }

    $parent = $document->getElementsByTagName('parent')->item(0);
    if ([] === $licenses && null !== $parent) {
        $coordinate = static fn (string $name): string => trim($parent->getElementsByTagName($name)->item(0)->textContent ?? '');

        return pom_licenses($cache, $coordinate('groupId'), $coordinate('artifactId'), $coordinate('version'));
    }

    return $licenses;
}

/**
 * Keep the layout in sync with render() in crates/nativella/src/link_kit.rs.
 *
 * @param string                                   $lgpl     the code under the LGPL and its sources (lgpl()), '' when there is none
 * @param list<array{title: string, text: string}> $sections
 *
 * @return string $file
 */
function write(string $file, string $platform, string $intro, bool $includesPhp, string $lgpl, array $sections): string
{
    $text = head($platform, $intro, $includesPhp);

    if ('' !== $lgpl) {
        $text .= "\n{$lgpl}";
    }

    $text .= "\nContents:\n";
    foreach ($sections as $index => $section) {
        $text .= \sprintf("  %d. %s\n", $index + 1, $section['title']);
    }

    foreach ($sections as $index => $section) {
        $heading = \sprintf('%d. %s', $index + 1, $section['title']);
        $text .= "\n\n".str_repeat('=', 79)."\n{$heading}\n".str_repeat('=', 79)."\n\n".$section['text'];
    }

    fs()->dumpFile(variable('root_dir')."/{$file}", $text);

    return $file;
}

/**
 * The title of the notices, and what they are about. Keep in sync with
 * TITLE in crates/nativella/src/notices.rs.
 */
function head(string $platform, string $intro, bool $includesPhp): string
{
    $title = \sprintf('Third-party notices of Nativella %s, %s', workspace_package('version'), $platform);
    $text = "{$title}\n".str_repeat('=', \strlen($title))."\n\n".wordwrap($intro, 79)."\n";

    if ($includesPhp) {
        // What the PHP License asks every redistribution to say
        $text .= "\nThis product includes PHP software, freely available from\n<http://www.php.net/software/>.\n";
    }

    return $text;
}

/**
 * The heading of a license, wrapped.
 */
function heading(string $title): string
{
    return "\n".wordwrap("--- {$title} ---", 79)."\n\n";
}

/**
 * From a php_version.h: #define PHP_VERSION "8.5.11".
 */
function php_version(string $header): string
{
    $content = (string) file_get_contents(variable('root_dir')."/{$header}");

    if (!preg_match('{^#define PHP_VERSION "([^"]+)"}m', $content, $matches)) {
        throw new \RuntimeException(\sprintf('%s defines no PHP_VERSION.', $header));
    }

    return $matches[1];
}

/**
 * A key of [workspace.package] in the root Cargo.toml: the version or the
 * repository of the crates.
 */
function workspace_package(string $key): string
{
    $manifest = (string) file_get_contents(variable('root_dir').'/Cargo.toml');

    if (!preg_match('{^\[workspace\.package\][^\[]*^'.preg_quote($key).' = "([^"]+)"}ms', $manifest, $matches)) {
        throw new \LogicException(\sprintf('The root Cargo.toml has no %s in [workspace.package].', $key));
    }

    return $matches[1];
}

/**
 * The Rust target of a platform of the builder.
 */
function target_triple(string $platform): string
{
    return match ($platform) {
        'linux-aarch64' => 'aarch64-unknown-linux-gnu',
        'linux-x86_64' => 'x86_64-unknown-linux-gnu',
        'macos-aarch64' => 'aarch64-apple-darwin',
        'macos-x86_64' => 'x86_64-apple-darwin',
        default => throw new \LogicException(\sprintf('builder_platform() names no platform %s.', $platform)),
    };
}
