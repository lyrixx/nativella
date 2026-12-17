<?php

namespace link_kit;

use function Castor\fs;
use function Castor\io;
use function Castor\variable;
use function docker\builder_path;
use function docker\builder_platform;
use function docker\capture_in_builder;
use function docker\run_in_builder;

/*
 * The link kit: what `nativella build` links an executable with only the
 * extensions of an application from (crates/nativella/src/link_kit.rs),
 * without Rust nor the sources of PHP. nativella:build writes it into dist/,
 * next to the nativella command, from the same cargo command, on Linux with
 * the static PHP; nativella:package publishes it. It holds:
 *
 * - rust/: the Rust part of the nativella command, compiled: LTO makes it one
 *   object, with the archives of the crates that have C (ring, ext-php-rs)
 *   and of compiler_builtins;
 * - php/lib/: the static PHP, with every extension of EXTENSIONS, and the
 *   libraries they need, with ICU's stub of its data in the place of its
 *   data, which the nativella command carries apart;
 * - php/registration.o: PHP's php_register_internal_extensions(), which
 *   registers the modules the link takes (write_registration());
 * - bin/: GNU ld, the linker, with its libraries, from the static service;
 * - sysroot/: what the C compiler would add to the link, from the static
 *   service, for its glibc 2.35: the start files of glibc and GCC,
 *   libgcc.a, libc_nonshared.a, and a stub of each shared library the
 *   executable loads (write_stubs()). The link then needs nothing of the
 *   machine, and the executable runs where the releases run;
 * - licenses/: the copyright file of each Ubuntu package bin/ and sysroot/
 *   come from, named by its source package and version, and SOURCES.txt,
 *   the pages of their sources;
 * - link-kit.json: the extensions, the symbols of their modules, what each
 *   requires, the arguments of ld, the source of each library, the parts of
 *   the third-party notices, and the SHA-256 of each file.
 */

/**
 * The extensions PHP 8.5 always builds, which no configure option leaves out:
 * every application has them.
 */
const MANDATORY = ['date', 'hash', 'json', 'lexbor', 'opcache', 'pcre', 'random', 'reflection', 'spl', 'standard', 'uri'];

/**
 * What the static service links for a library of glibc or GCC: the files of
 * its linker script (/usr/lib/x86_64-linux-gnu/libc.so), the shared ones by
 * their SONAME, or nothing for those glibc 2.34 merged into libc, whose
 * static archive is empty. The kit has a stub of each shared one.
 */
const SCRIPTED_LIBRARIES = [
    'c' => ['libc.so.6', 'libc_nonshared.a'],
    'dl' => [],
    'gcc_s' => ['libgcc_s.so.1', 'libgcc.a'],
    'm' => ['libm.so.6', 'libmvec.so.1'],
    'pthread' => [],
    'rt' => [],
    'util' => [],
];

/**
 * The source of each static library of the static PHP, as static-php-cli
 * names it in its license files (buildroot/license/<source>_LICENSE.txt):
 * the notices of an application list a library when its link takes code
 * from one of its archives.
 */
const LIBRARY_SOURCES = [
    'libcharset.a' => 'libiconv',
    'libcrypto.a' => 'openssl',
    'libcurl.a' => 'curl',
    'libiconv.a' => 'libiconv',
    'libicudata.a' => 'icu',
    'libicudata_stub.a' => 'icu',
    'libicui18n.a' => 'icu',
    'libicuio.a' => 'icu',
    'libicutest.a' => 'icu',
    'libicutu.a' => 'icu',
    'libicuuc.a' => 'icu',
    'liblzma.a' => 'xz',
    'libphp.a' => 'php-src',
    'libsodium.a' => 'libsodium',
    'libsqlite3.a' => 'sqlite',
    'libssl.a' => 'openssl',
    'libxml2.a' => 'libxml2',
    'libz.a' => 'zlib',
    'libzip.a' => 'libzip',
];

/** Keep in sync with FORMAT in crates/nativella/src/link_kit/kit.rs */
const FORMAT = 1;

/**
 * The platforms that have a kit: write_stubs() writes x86-64 assembly, and
 * the Rust side has the same condition (crates/nativella/src/link_kit.rs).
 */
const PLATFORMS = ['linux-x86_64'];

const DESCRIPTION = 'link-kit.json';

/**
 * The kit of $platform: its directory in dist/, and its archive in a release,
 * with .tar.xz. Keep in sync with Kit::release() in crates/nativella/src/link_kit/kit.rs.
 */
function name(string $platform): string
{
    return "nativella-link-kit-{$platform}";
}

/**
 * Whether nativella:build writes a kit: on a platform of PLATFORMS, with the
 * static PHP.
 */
function enabled(bool $staticPhp): bool
{
    return $staticPhp && \in_array(builder_platform(), PLATFORMS, true);
}

/**
 * The options of `cargo rustc -p nativella --bin nativella` that keep what
 * the kit is made of, for write(): the arguments of the link, and its
 * objects (-C save-temps). They change only the files of the build, not the
 * executable.
 *
 * @param string $targetDir the target directory of cargo, on this machine
 *
 * @return list<string>
 */
function rustc_options(string $targetDir): array
{
    return ['--', '--print', 'link-args='.builder_path(substr(link_args_file($targetDir), \strlen(variable('root_dir')) + 1)), '-C', 'save-temps'];
}

/**
 * Whether the kit of dist/ comes from the last link of rustc_options():
 * rustc prints its arguments at each link.
 *
 * @param string $targetDir the target directory of cargo, on this machine
 */
function up_to_date(string $targetDir): bool
{
    $description = variable('root_dir').'/dist/'.name(builder_platform()).'/'.DESCRIPTION;
    $arguments = link_args_file($targetDir);

    return is_file($description) && is_file($arguments) && filemtime($description) >= filemtime($arguments);
}

/**
 * Whether the files the last link of rustc_options() names are all there:
 * write() removes them, and a target directory restored from a cache lacks
 * them.
 *
 * @param string $targetDir the target directory of cargo, on this machine
 */
function link_kept(string $targetDir): bool
{
    $file = link_args_file($targetDir);
    if (!is_file($file)) {
        return false;
    }

    // Those of the toolchain stay
    foreach (linker_arguments((string) file_get_contents($file)) as $argument) {
        if ((str_ends_with($argument, '.rlib') || str_ends_with($argument, '.o')) && str_starts_with($argument, builder_path().'/') && !is_file(host_path($argument))) {
            return false;
        }
    }

    return true;
}

/**
 * Writes the kit into dist/, from the last link of `cargo rustc` with
 * rustc_options(), and of the static PHP: its directory, for `nativella
 * build --link-kit`, and nativella:package archives it.
 *
 * @param string $targetDir the target directory of cargo, on this machine
 * @param string $notices   the parts of the notices of the kit (notices\link_kit_file()), from the root of the repository
 *
 * @return string the directory of the kit, from the root of the repository
 */
function write(string $targetDir, string $notices): string
{
    $platform = builder_platform();
    $root = variable('root_dir');
    $kit = 'dist/'.name($platform);
    $icuData = \static_php\icu_data_file();

    io()->title("Writing the link kit into {$kit}");

    fs()->remove("{$root}/{$kit}");
    fs()->mkdir(["{$root}/{$kit}/bin/lib", "{$root}/{$kit}/php/lib", "{$root}/{$kit}/rust", "{$root}/{$kit}/sysroot"]);
    $arguments = linker_arguments((string) file_get_contents(link_args_file($targetDir)));

    $archives = [];
    foreach (glob("{$root}/static-php/buildroot/lib/*.a") ?: [] as $library) {
        // ICU's data stays apart: its stub in its place
        if (null !== $icuData && 'libicudata.a' === basename($library)) {
            $library = \static_php\icu_data_dir().'/libicudata_stub.a';
        }
        fs()->copy($library, "{$root}/{$kit}/php/lib/".basename($library));
        $archives['php/lib/'.basename($library)] = LIBRARY_SOURCES[basename($library)] ?? throw new \RuntimeException(\sprintf('The static PHP has %s, whose source LIBRARY_SOURCES in %s lacks.', basename($library), __FILE__));
    }
    ksort($archives);
    $archivePaths = array_map(static fn (string $path): string => "{kit}/{$path}", array_keys($archives));

    // The other libraries by their SONAME: the kit has their stubs
    $sonames = sonames(array_values(array_filter(
        array_map(static fn (string $argument): ?string => preg_match('{^-l([\w.+-]+)$}', $argument, $match) ? $match[1] : null, $arguments),
        static fn (?string $library): bool => null !== $library && 'php' !== $library && !isset(SCRIPTED_LIBRARIES[$library]),
    )));

    // The arguments of cc, as those of ld, in the place of what it adds
    $link = [];
    $libraries = [];
    // From the builder, which has the toolchain of Rust
    $copies = [];
    $skip = false;
    foreach ($arguments as $i => $argument) {
        if ($skip) {
            $skip = false;
            continue;
        }
        if (str_ends_with($argument, '.rcgu.o')) {
            $copies = [...$copies, $argument, builder_path("{$kit}/rust/nativella.o")];
            $link = [...$link, '{kit}/rust/nativella.o', '{kit}/php/registration.o', '{objects}'];
        } elseif (preg_match('{/lib(nativella_runtime|ext_php_rs|ring|compiler_builtins)-[0-9a-f]+\.rlib$}', $argument, $match)) {
            // The rlib of the runtime holds PHP, and nothing else with LTO:
            // the PHP of the kit instead, which ext-php-rs uses too
            if ('nativella_runtime' === $match[1]) {
                $link = [...$link, '--start-group', '{kit}/rust/libext_php_rs.rlib', ...$archivePaths, '--end-group'];
                continue;
            }
            $copies = [...$copies, $argument, builder_path("{$kit}/rust/lib{$match[1]}.rlib")];
            if ('ext_php_rs' !== $match[1]) {
                $link[] = "{kit}/rust/lib{$match[1]}.rlib";
            }
        } elseif ('-o' === $argument) {
            $link = [...$link, '-o', '{output}'];
            $skip = true;
        } elseif ('-L' === $argument) {
            // The directories of the build: the kit has what they hold
            $skip = true;
        } elseif (\in_array($argument, ['-m64', '-nodefaultlibs', '-pie', '-fuse-ld=lld'], true) || str_starts_with($argument, '-B')) {
            // What cc_link() gives, and the lld of rustc
            continue;
        } elseif (str_ends_with($argument, '.rlib') || str_ends_with($argument, '.o')) {
            throw new \RuntimeException(\sprintf('The link of nativella has a file the kit does not know: %s.', $argument));
        } elseif (str_starts_with($argument, '-Wl,')) {
            $link = [...$link, ...explode(',', substr($argument, 4))];
        } elseif (preg_match('{^-l(:?)([\w.+-]+)$}', $argument, $match)) {
            if ('php' === $match[2]) {
                continue;
            }
            $files = ':' === $match[1] ? [$match[2]] : SCRIPTED_LIBRARIES[$match[2]] ?? [$sonames[$match[2]]];
            foreach ($files as $file) {
                $link[] = "{kit}/sysroot/{$file}";
                if (str_contains($file, '.so')) {
                    $libraries[$file] = true;
                }
            }
        } else {
            throw new \RuntimeException(\sprintf('The link of nativella has an argument the kit does not know: %s.', $argument));
        }
    }

    run_in_builder(['bash', '-c', 'while [ $# -gt 0 ]; do cp "$1" "$2"; shift 2; done', 'copy', ...$copies], service: \static_php\SERVICE);

    $extensions = with_objects(json_decode((string) file_get_contents(extensions_file()), true, flags: \JSON_THROW_ON_ERROR));
    write_registration($extensions, "{$kit}/php/registration.o");

    // The executables are stripped anyway (--strip-all): without the debug
    // information of PHP and of its libraries, the kit is 100 MB smaller, and
    // links the same bytes
    $compiled = array_map(
        static fn (string $path): string => builder_path(substr($path, \strlen($root) + 1)),
        [...glob("{$root}/{$kit}/php/lib/*.a") ?: [], ...glob("{$root}/{$kit}/rust/*") ?: []],
    );
    run_in_builder(['strip', '--strip-debug', ...$compiled], service: \static_php\SERVICE);

    [$before, $after, $dynamicLinker] = cc_link($kit);
    // The dynamic linker, as the linker script of libc adds it
    $link = [...$before, ...$link, '{kit}/sysroot/'.basename($dynamicLinker), ...$after];
    write_stubs($kit, [...array_keys($libraries), basename($dynamicLinker)], $targetDir);
    write_linker($kit);
    write_sources($kit);

    $description = [
        'format' => FORMAT,
        'nativellaVersion' => \notices\workspace_package('version'),
        'phpVersion' => \notices\php_version('static-php/buildroot/include/php/main/php_version.h'),
        'platform' => $platform,
        'icuData' => null === $icuData ? null : basename($icuData, '.dat'),
        'extensions' => $extensions,
        'mandatory' => MANDATORY,
        'linker' => 'bin/ld',
        'link' => $link,
        'archives' => $archives,
        'notices' => json_decode((string) file_get_contents("{$root}/{$notices}"), true, flags: \JSON_THROW_ON_ERROR),
        'files' => files("{$root}/{$kit}"),
    ];
    fs()->dumpFile("{$root}/{$kit}/".DESCRIPTION, json_encode($description, \JSON_PRETTY_PRINT | \JSON_UNESCAPED_SLASHES | \JSON_UNESCAPED_UNICODE | \JSON_THROW_ON_ERROR)."\n");
    remove_temps($arguments);

    io()->success(\sprintf('The link kit is in %s (%.1f MB): nativella build --link-kit %1$s links with it.', $kit, directory_size("{$root}/{$kit}") / 1048576));

    return $kit;
}

/**
 * The extensions of describe_extensions(), each with the member of libphp.a
 * that defines its module: a link takes the extension when its map names
 * that member.
 *
 * @param list<array{name: string, symbol: string, requires: list<string>}> $extensions
 *
 * @return list<array{name: string, symbol: string, object: string, requires: list<string>}>
 */
function with_objects(array $extensions): array
{
    $defined = capture_in_builder(['nm', '-A', '-g', '--defined-only', builder_path('static-php/buildroot/lib/libphp.a')], \static_php\SERVICE);

    return array_map(static function (array $extension) use ($defined): array {
        if (!preg_match('{^[^:\n]+:([^:\n]+):\S* [DBR] '.preg_quote($extension['symbol']).'$}m', $defined, $matches)) {
            throw new \RuntimeException(\sprintf('No member of libphp.a defines %s.', $extension['symbol']));
        }

        return ['name' => $extension['name'], 'symbol' => $extension['symbol'], 'object' => $matches[1], 'requires' => $extension['requires']];
    }, $extensions);
}

/**
 * Compiles PHP's php_register_internal_extensions() for the kit, into
 * $object, from the root of the repository: it registers the modules the
 * link takes, in the order of PHP, as `nativella build` selects them with
 * -u. Each module is a weak reference, which takes nothing into the link,
 * and is null when the link has not taken it.
 *
 * @param list<array{name: string, symbol: string}> $extensions
 */
function write_registration(array $extensions, string $object): void
{
    $source = "/* Written by castor nativella:build (.castor/link-kit.php). */\n"
        ."typedef struct _zend_module_entry zend_module_entry;\n"
        ."extern int php_register_extensions(zend_module_entry * const *ptr, int count);\n";
    foreach ($extensions as $extension) {
        $source .= "extern zend_module_entry {$extension['symbol']} __attribute__((weak, visibility(\"hidden\")));\n";
    }
    $source .= "static zend_module_entry * const all[] = {\n";
    foreach ($extensions as $extension) {
        $source .= "\t&{$extension['symbol']},\n";
    }
    $source .= "};\n"
        ."int php_register_internal_extensions(void)\n{\n"
        ."\tzend_module_entry *linked[sizeof(all) / sizeof(all[0])];\n"
        ."\tint count = 0;\n"
        ."\tfor (unsigned i = 0; i < sizeof(all) / sizeof(all[0]); i++) {\n"
        ."\t\tif (all[i]) {\n\t\t\tlinked[count++] = all[i];\n\t\t}\n\t}\n"
        ."\treturn php_register_extensions(linked, count);\n}\n";

    $file = \dirname($object).'/registration.c';
    fs()->dumpFile(variable('root_dir')."/{$file}", $source);
    run_in_builder(['cc', '-c', '-O2', '-fPIC', '-o', builder_path($object), builder_path($file)], service: \static_php\SERVICE);
    fs()->remove(variable('root_dir')."/{$file}");
}

/**
 * Removes what -C save-temps keeps, about 1 GB a build, which the CI would
 * cache: the object of rustc, its bitcode, and the files of each link.
 *
 * @param list<string> $arguments the arguments of the last link
 */
function remove_temps(array $arguments): void
{
    $object = array_values(array_filter($arguments, static fn (string $argument): bool => str_ends_with($argument, '.rcgu.o')))[0] ?? throw new \RuntimeException('The link of nativella has no object of rustc.');
    $out = \dirname(host_path($object));

    fs()->remove([
        ...glob("{$out}/*.rcgu.*") ?: [],
        ...glob("{$out}/rustc*", \GLOB_ONLYDIR) ?: [],
        ...glob("{$out}/rmeta*", \GLOB_ONLYDIR) ?: [],
    ]);
}

/**
 * Where rustc prints the arguments of the link (rustc_options()), on this
 * machine: out of the profiles, which nativella:prune-target prunes.
 */
function link_args_file(string $targetDir): string
{
    return "{$targetDir}/link-kit-args.txt";
}

/**
 * A path of the builder, on this machine.
 */
function host_path(string $path): string
{
    $builder = builder_path();
    if (!str_starts_with($path, "{$builder}/")) {
        throw new \RuntimeException(\sprintf('The link of nativella names %s, out of the repository.', $path));
    }

    return variable('root_dir').substr($path, \strlen($builder));
}

/**
 * The arguments of the link, from the line rustc prints (--print link-args):
 * the environment, then the linker and its arguments, each in double quotes.
 *
 * @return list<string>
 */
function linker_arguments(string $line): array
{
    preg_match_all('{"((?:[^"\\\\]|\\\\.)*)"}', $line, $matches);
    $tokens = array_map(static fn (string $token): string => stripcslashes($token), $matches[1]);
    $linker = array_search('cc', $tokens, true);
    if (false === $linker) {
        throw new \RuntimeException('rustc printed no link with cc.');
    }

    return \array_slice($tokens, $linker + 1);
}

/**
 * Where describe_extensions() writes, in the static PHP: the CI caches it.
 */
function extensions_file(): string
{
    return variable('root_dir').'/static-php/buildroot/nativella-extensions.json';
}

/**
 * Writes the extensions of the static PHP, from its sources, which the
 * build of PHP has: in the order PHP registers them
 * (main/internal_functions.c), with the symbol of their module and the
 * extensions they require (ZEND_MOD_REQUIRED). Each symbol must be in
 * libphp.a.
 */
function describe_extensions(): void
{
    $phpLib = builder_path('static-php/buildroot/lib');
    $root = variable('root_dir');
    $source = "{$root}/static-php/source/php-src";
    $registration = (string) file_get_contents("{$source}/main/internal_functions.c");
    preg_match_all('{^\s*phpext_(\w+)_ptr,}m', $registration, $matches);
    $names = $matches[1];
    if (array_diff(MANDATORY, $names)) {
        throw new \RuntimeException(\sprintf('The static PHP lacks extensions it always has: %s.', implode(', ', array_diff(MANDATORY, $names))));
    }

    $defined = capture_in_builder(['nm', '-g', '--defined-only', "{$phpLib}/libphp.a"], \static_php\SERVICE);
    $extensions = [];
    foreach ($names as $name) {
        $defines = [];
        $requires = [];
        $files = new \RecursiveIteratorIterator(new \RecursiveDirectoryIterator("{$source}/ext/{$name}", \FilesystemIterator::SKIP_DOTS));
        foreach ($files as $file) {
            $path = $file->getPathname();
            if (str_ends_with($path, '.h')) {
                preg_match_all('{^#\s*define\s+(\w+_ptr)\s+&?\s*(\w+)\s*$}m', (string) file_get_contents($path), $matches, \PREG_SET_ORDER);
                foreach ($matches as [, $macro, $value]) {
                    $defines[$macro] ??= $value;
                }
            }
            if (str_ends_with($path, '.c') && \dirname($path) === "{$source}/ext/{$name}") {
                preg_match_all('{ZEND_MOD_REQUIRED\("(\w+)"\)}', (string) file_get_contents($path), $required);
                $requires = [...$requires, ...array_map(strtolower(...), $required[1])];
            }
        }
        // phpext_standard_ptr is basic_functions_module_ptr, which is
        // &basic_functions_module
        $symbol = "phpext_{$name}_ptr";
        for ($i = 0; isset($defines[$symbol]) && $i < 3; ++$i) {
            $symbol = $defines[$symbol];
        }
        if (str_ends_with($symbol, '_ptr') || !preg_match("{ [DBR] {$symbol}$}m", $defined)) {
            throw new \RuntimeException(\sprintf('The module of %s is not in libphp.a: %s.', $name, $symbol));
        }
        $requires = array_values(array_unique($requires));
        sort($requires);
        if ($unknown = array_diff($requires, $names)) {
            throw new \RuntimeException(\sprintf('%s requires %s, which the static PHP does not have.', $name, implode(', ', $unknown)));
        }
        $extensions[] = ['name' => $name, 'symbol' => $symbol, 'requires' => $requires];
    }

    fs()->dumpFile(extensions_file(), json_encode($extensions, \JSON_PRETTY_PRINT | \JSON_UNESCAPED_SLASHES | \JSON_THROW_ON_ERROR)."\n");
}

/**
 * What cc of the static service gives ld around the arguments of a link,
 * with -pie and -nodefaultlibs, as rustc links: its options, and its start
 * and end files, which it copies into the sysroot of the kit. Returns the
 * arguments before those of the link, those after, and the dynamic linker.
 *
 * @return array{list<string>, list<string>, string}
 */
function cc_link(string $kit): array
{
    $line = capture_in_builder(['bash', '-c', 'cc -### -pie -nodefaultlibs -o NATIVELLA_OUTPUT NATIVELLA_OBJECTS 2>&1 | grep collect2'], \static_php\SERVICE);
    // Its arguments, some of them quoted
    preg_match_all('{"(?:[^"\\\\]|\\\\.)*"|\S+}', $line, $matches);
    $tokens = array_map(static fn (string $token): string => str_starts_with($token, '"') ? stripcslashes(substr($token, 1, -1)) : $token, $matches[0]);

    $before = [];
    $after = [];
    $files = [];
    $dynamicLinker = null;
    $objects = false;
    foreach (\array_slice($tokens, 1) as $i => $token) {
        $previous = $tokens[$i] ?? '';
        if ('NATIVELLA_OBJECTS' === $token) {
            $objects = true;
        } elseif (str_ends_with($token, '.o')) {
            $files[] = $token;
            if ($objects) {
                $after[] = '{kit}/sysroot/'.basename($token);
            } else {
                $before[] = '{kit}/sysroot/'.basename($token);
            }
        } elseif ('-plugin' === $token || str_starts_with($token, '-plugin-opt') || str_starts_with($token, '-L') || \in_array($token, ['-o', 'NATIVELLA_OUTPUT'], true) || '-plugin' === $previous) {
            continue;
        } else {
            $before[] = $token;
            if ('-dynamic-linker' === $previous) {
                $dynamicLinker = $token;
            }
        }
    }
    if (null === $dynamicLinker || !$objects) {
        throw new \RuntimeException(\sprintf('cc of the static service links in a way the kit does not know: %s', $line));
    }

    foreach (['libgcc.a', 'libc_nonshared.a'] as $archive) {
        $files[] = capture_in_builder(['cc', "-print-file-name={$archive}"], \static_php\SERVICE);
    }
    run_in_builder(['cp', ...$files, builder_path("{$kit}/sysroot")], service: \static_php\SERVICE);
    write_licenses($kit, $files);

    return [$before, $after, $dynamicLinker];
}

/**
 * Writes into the sysroot of the kit a stub of each shared library of
 * $sonames, as the static service has it: a library of the same SONAME,
 * which defines what the library exports, by default, under the same
 * version, type and size, and holds no code. ld links against the stubs as
 * against the libraries, so the executable needs the glibc of the static
 * service, whatever the machine that links, which needs none of them.
 *
 * @param list<string> $sonames
 * @param string       $targetDir the target directory of cargo, on this machine, where the sources of the stubs go
 */
function write_stubs(string $kit, array $sonames, string $targetDir): void
{
    $root = variable('root_dir');
    $script = 'for soname in "$@"; do path=$(cc -print-file-name="$soname"); echo "### $soname $path"; readelf --dyn-syms -W "$path"; done';
    $output = capture_in_builder(['bash', '-c', $script, 'stubs', ...$sonames], \static_php\SERVICE);

    $sources = substr("{$targetDir}/link-kit-stubs", \strlen($root) + 1);
    fs()->remove("{$root}/{$sources}");
    $commands = [];
    foreach (preg_split('{^### }m', $output, -1, \PREG_SPLIT_NO_EMPTY) ?: [] as $library) {
        [$header, $table] = explode("\n", $library, 2) + [1 => ''];
        [$soname, $path] = explode(' ', $header, 2) + [1 => ''];
        if (!str_starts_with($path, '/')) {
            throw new \RuntimeException(\sprintf('The static service has no %s.', $soname));
        }

        $assembly = '';
        $versions = [];
        preg_match_all('{^\s*\d+: ([0-9a-f]+)\s+(\S+) (FUNC|IFUNC|OBJECT|TLS)\s+(GLOBAL|WEAK|UNIQUE)\s+(?:DEFAULT|PROTECTED)\s+\d+ ([\w.$]+)(?:@@([\w.]+))?$}m', $table, $symbols, \PREG_SET_ORDER | \PREG_UNMATCHED_AS_NULL);
        foreach ($symbols as [, $value, $size, $type, $binding, $name, $version]) {
            $version ??= '';
            if ('GLIBC_PRIVATE' === $version) {
                continue;
            }
            $size = str_starts_with($size, '0x') ? (int) hexdec($size) : (int) $size;
            // The alignment of its address, which the copy of an object
            // in the executable takes
            $value = (int) hexdec($value);
            $alignment = 0 === $value ? 64 : min(64, $value & -$value);
            $assembly .= match ($type) {
                'FUNC', 'IFUNC' => "\t.text\n",
                'OBJECT' => "\t.data\n\t.balign {$alignment}\n",
                'TLS' => "\t.section .tbss,\"awT\",@nobits\n\t.balign {$alignment}\n",
            };
            $assembly .= \sprintf("\t.%s %s\n\t.type %2\$s, %s\n", 'WEAK' === $binding ? 'weak' : 'globl', $name, match ($type) {
                'FUNC', 'IFUNC' => '@function',
                'OBJECT' => '@object',
                'TLS' => '@tls_object',
            });
            $assembly .= 'FUNC' === $type || 'IFUNC' === $type ? "{$name}:\n" : \sprintf("\t.size %s, %d\n%1\$s:\n\t.zero %d\n", $name, $size, max($size, 1));
            if ('' !== $version) {
                $versions[$version][] = $name;
            }
        }
        if ('' === $assembly) {
            throw new \RuntimeException(\sprintf('%s exports nothing the kit can link against.', $path));
        }

        fs()->dumpFile("{$root}/{$sources}/{$soname}.s", $assembly."\t.section .note.GNU-stack,\"\",@progbits\n");
        $command = \sprintf('cc -shared -nostdlib -Wl,-soname,%s -o %s %s', escapeshellarg($soname), escapeshellarg(builder_path("{$kit}/sysroot/{$soname}")), escapeshellarg(builder_path("{$sources}/{$soname}.s")));
        if ([] !== $versions) {
            $map = '';
            foreach ($versions as $version => $names) {
                $map .= "{$version} {\n\tglobal:\n\t\t".implode(";\n\t\t", $names).";\n};\n";
            }
            fs()->dumpFile("{$root}/{$sources}/{$soname}.map", $map);
            $command .= ' -Wl,--version-script='.escapeshellarg(builder_path("{$sources}/{$soname}.map"));
        }
        $commands[] = $command;
    }

    run_in_builder(['bash', '-ec', implode("\n", $commands)], service: \static_php\SERVICE);
    fs()->remove("{$root}/{$sources}");
}

/**
 * The SONAME of each library of the system, from the static service: what
 * the executable records, and the name of its stub in the kit.
 *
 * @param list<string> $libraries
 *
 * @return array<string, string>
 */
function sonames(array $libraries): array
{
    // Where the compiler finds each one, then its SONAME: one line each
    $script = 'for library in "$@"; do printf "%s " "$library"; readelf -d "$(cc -print-file-name="lib$library.so")" | sed -n "s/.*(SONAME).*\\[\\(.*\\)\\]/\\1/p"; done';
    $lines = capture_in_builder(['bash', '-c', $script, 'sonames', ...$libraries], \static_php\SERVICE);

    $sonames = [];
    foreach (explode("\n", trim($lines)) as $line) {
        [$library, $soname] = explode(' ', $line, 2) + [1 => ''];
        if ('' === $soname) {
            throw new \RuntimeException(\sprintf('lib%s.so has no SONAME.', $library));
        }
        $sonames[$library] = $soname;
    }

    return $sonames;
}

/**
 * Copies GNU ld of the static service into the kit, bin/ld, with the
 * libraries of binutils it loads, in bin/lib/: `nativella build` runs it
 * with them, on any machine with the glibc of the releases.
 */
function write_linker(string $kit): void
{
    $script = 'ld=$(readlink -f "$(command -v ld.bfd)"); echo "$ld"; ldd "$ld" | sed -n "s|.* => \(/[^ ]*\) .*|\1|p" | grep -vE "/(libc|libm|libdl|libpthread)\.so"';
    [$linker, $libraries] = explode("\n", capture_in_builder(['bash', '-ec', $script], \static_php\SERVICE), 2) + [1 => ''];
    $libraries = array_values(array_filter(explode("\n", $libraries)));
    run_in_builder(['cp', $linker, builder_path("{$kit}/bin/ld")], service: \static_php\SERVICE);
    run_in_builder(['cp', '-L', ...$libraries, builder_path("{$kit}/bin/lib")], service: \static_php\SERVICE);
    write_licenses($kit, [$linker, ...$libraries]);
}

/**
 * Copies into licenses/ of the kit the copyright file of the Ubuntu package
 * of each of $paths, in the static service, as licenses/<source package>-
 * <version>.txt, with the licenses of /usr/share/common-licenses/ they refer
 * to, and adds the page of the sources of that version to
 * licenses/SOURCES.txt.
 *
 * @param list<string> $paths
 */
function write_licenses(string $kit, array $paths): void
{
    // dpkg knows a file by the path its package installs, which may not be
    // the one the merged /usr gives. The name goes without the epoch (1:)
    $script = 'for path in "$@"; do package=; for candidate in "$path" "$(realpath "$path")" "${path#/usr}" "$(realpath "$path" | sed "s|^/usr||")"; do package=$(dpkg -S "$candidate" 2>/dev/null | head -1 | cut -d: -f1) && [ -n "$package" ] && break; done; [ -n "$package" ] || { echo "No package installs $path." >&2; exit 1; }; source=$(dpkg-query -W -f="\${source:Package}" "$package"); version=$(dpkg-query -W -f="\${source:Version}" "$package"); cp "/usr/share/doc/$package/copyright" "$0/$source-${version#*:}.txt"; echo "https://launchpad.net/ubuntu/+source/$source/$version" >> "$0/SOURCES.txt"; grep -ohE "/usr/share/common-licenses/[A-Za-z0-9.+-]+" "$0/$source-${version#*:}.txt" | sort -u | while read -r license; do if [ -f "$license" ]; then cp "$license" "$0/"; fi; done; done';
    fs()->mkdir(variable('root_dir')."/{$kit}/licenses");
    run_in_builder(['bash', '-ec', $script, builder_path("{$kit}/licenses"), ...$paths], service: \static_php\SERVICE);
}

/**
 * Heads licenses/SOURCES.txt, which write_licenses() fills, and keeps each
 * source once.
 */
function write_sources(string $kit): void
{
    $file = variable('root_dir')."/{$kit}/licenses/SOURCES.txt";
    $pages = array_unique(array_filter(explode("\n", (string) file_get_contents($file))));
    sort($pages);

    fs()->dumpFile($file, "bin/ and sysroot/ come from these packages of Ubuntu 22.04, whose sources\nthe archive of Ubuntu keeps, at these versions:\n\n".implode("\n", $pages)."\n");
}

/**
 * The SHA-256 of each file of the kit, by its path in the kit.
 *
 * @return array<string, string>
 */
function files(string $kit): array
{
    $files = [];
    foreach (new \RecursiveIteratorIterator(new \RecursiveDirectoryIterator($kit, \FilesystemIterator::SKIP_DOTS)) as $file) {
        $path = substr($file->getPathname(), \strlen($kit) + 1);
        if (DESCRIPTION !== $path) {
            $files[$path] = hash_file('sha256', $file->getPathname()) ?: throw new \RuntimeException(\sprintf('Cannot read %s.', $file->getPathname()));
        }
    }
    ksort($files);

    return $files;
}

function directory_size(string $directory): int
{
    $size = 0;
    foreach (new \RecursiveIteratorIterator(new \RecursiveDirectoryIterator($directory, \FilesystemIterator::SKIP_DOTS)) as $file) {
        $size += $file->getSize();
    }

    return $size;
}
