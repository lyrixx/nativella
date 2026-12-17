<?php

namespace qa;

use Castor\Attribute\AsOption;
use Castor\Attribute\AsTask;
use project\Project;
use Symfony\Component\Console\Input\InputOption;
use Symfony\Contracts\HttpClient\Exception\ExceptionInterface as HttpExceptionInterface;

use function Castor\context;
use function Castor\finder;
use function Castor\fs;
use function Castor\http_request;
use function Castor\io;
use function Castor\run;
use function Castor\variable;
use function docker\builder_path;
use function docker\builder_platform;
use function docker\docker_exit_code;
use function download\verified;
use function nativella\mirror;
use function project\demo_names;
use function project\install_if_missing as install_project_if_missing;
use function project\select;
use function worktree\get_worktree_name;
use function worktree\get_worktree_ports;

const TOOLS = ['php-cs-fixer', 'phpstan', 'twig-cs-fixer'];

/** cargo-audit, which checks Cargo.lock against the advisories of RustSec: tools/cargo-audit/ */
const CARGO_AUDIT_VERSION = '0.23.0';

/**
 * The SHA-256 of the cargo-audit of each platform of the builder, as its
 * release gives them: `gh release view cargo-audit/v<CARGO_AUDIT_VERSION>
 * --repo rustsec/rustsec --json assets --jq '.assets[] | .name + " " + .digest'`.
 */
const CARGO_AUDIT_ARCHIVES = [
    'linux-aarch64' => ['aarch64-unknown-linux-gnu', '00eff3158429b9629abe8748e971f29f99ee53d4cff54a25072cbb15167bdda8'],
    'linux-x86_64' => ['x86_64-unknown-linux-musl', '4f01c74ed84b2dffd0b1d37012a62cdf2a92c96e25bdf8eec7fcc0d4d3eb7811'],
    'macos-aarch64' => ['aarch64-apple-darwin', '84101204e5b8013c9a8d7251766aebdef3e7fa1a3ef040cde44d65b48b8c4056'],
];

/**
 * Every check of the CI but the frontend, which needs the stack up (castor
 * start, then castor qa:frontend), and the smoke tests of the demos (castor
 * nativella:smoke).
 */
#[AsTask(description: 'Runs all QA tasks, but the frontend', aliases: ['qa'])]
function all(
    #[AsOption(description: 'Only report coding standard violations, do not fix them')]
    bool $dryRun = false,
): int {
    $versions = \versions\check();
    $securityAudit = securityAudit();
    $cs = cs($dryRun);
    $twigCs = twigCs($dryRun);
    $phpstan = phpstan();
    $phpunit = phpunit();
    $phpunitLowest = phpunit_lowest();
    $rust = rust();
    $rustAudit = rust_audit();

    return max($versions, $securityAudit, $cs, $twigCs, $phpstan, $phpunit, $phpunitLowest, $rust, $rustAudit);
}

#[AsTask(description: 'Installs tooling')]
function install(): void
{
    io()->title('Installing tooling');

    foreach (TOOLS as $tool) {
        if (0 !== docker_exit_code(['composer', 'install', '-n', '-o'], workDir: builder_path("tools/{$tool}"))) {
            throw new \RuntimeException(\sprintf('"composer install" failed in tools/%s.', $tool));
        }
    }

    install_zensical();
}

/**
 * Zensical, which builds the documentation, in a virtual environment of its
 * own: tools/zensical/.venv, with the versions of
 * tools/zensical/requirements.txt. Cheap when installed already.
 */
function install_zensical(): void
{
    $commands = [
        ['python3', '-m', 'venv', '.venv'],
        ['.venv/bin/pip', 'install', '--quiet', '--disable-pip-version-check', '--require-hashes', '-r', 'requirements.txt'],
    ];

    foreach ($commands as $command) {
        if (0 !== docker_exit_code($command, workDir: builder_path('tools/zensical'))) {
            throw new \RuntimeException(\sprintf('"%s" failed in tools/zensical.', implode(' ', $command)));
        }
    }
}

#[AsTask(description: 'Updates tooling')]
function update(): void
{
    io()->title('Updating QA tooling');

    foreach (TOOLS as $tool) {
        if (0 !== docker_exit_code(['composer', 'update', '-n', '-o'], workDir: builder_path("tools/{$tool}"))) {
            throw new \RuntimeException(\sprintf('"composer update" failed in tools/%s.', $tool));
        }
    }
}

/**
 * The test suite of each package and demo: `php artisan test` for a Laravel
 * application, PHPUnit otherwise.
 *
 * @param list<string> $project
 */
#[AsTask(description: 'Runs the test suites of the projects (PHPUnit)', aliases: ['phpunit'])]
function phpunit(
    #[AsOption(description: 'The project to test, e.g. demos/symfony (repeatable, default: all)', mode: InputOption::VALUE_IS_ARRAY | InputOption::VALUE_REQUIRED, autocomplete: 'project\complete_project_paths')]
    array $project = [],
): int {
    $exitCode = 0;

    foreach (array_map(install_project_if_missing(...), select($project)) as $p) {
        if (!$p->hasTests()) {
            continue;
        }

        io()->section("Running the tests of {$p->path}...");

        $command = $p->isLaravel() ? ['php', 'artisan', 'test'] : ['vendor/bin/phpunit'];

        $exitCode = max($exitCode, docker_exit_code($command, workDir: $p->builderDirectory()));
    }

    return $exitCode;
}

/**
 * Dependencies of dependencies whose lowest versions predate the PHP of the
 * packages: loading them raises deprecations that fail the tests run in a
 * process of their own, and say nothing of the packages. Ignored by the
 * packages that do not depend on them.
 */
const LOWEST_INDIRECT_DEPENDENCIES = [
    '--with', 'guzzlehttp/promises:^2.0.3',
    '--with', 'symfony/translation:^7.2',
];

/**
 * The test suites of the packages, with the lowest versions of their
 * dependencies that their constraints allow, which the demos never install:
 * in a copy of packages/, target/lowest/packages/, so that their vendor/
 * stays as it is. With the PHP of the builder, not the lowest one they allow,
 * but for Laravel 12: see lowest_runs().
 */
#[AsTask(name: 'phpunit-lowest', description: 'Runs the test suites of the packages with the lowest versions of their dependencies')]
function phpunit_lowest(): int
{
    $root = variable('root_dir');

    // With their path repositories (../nativella)
    mirror(
        finder()->in("{$root}/packages")->ignoreDotFiles(false)->exclude(['var', 'vendor'])->notName('composer.lock'),
        "{$root}/packages",
        "{$root}/target/lowest/packages",
    );

    $exitCode = 0;
    foreach (\project\all() as $package) {
        if (!$package->isPackage() || !$package->hasTests()) {
            continue;
        }

        $copy = new Project("target/lowest/{$package->path}");

        foreach (lowest_runs($package) as $run) {
            io()->section(\sprintf('Running the tests of %s with the lowest dependencies (%s)...', $package->path, implode(', ', [$run['php'], ...$run['constraints']])));

            $constraints = array_merge(...array_map(static fn (string $constraint): array => ['--with', $constraint], $run['constraints']));
            // Composer on the PHP of the run, which it resolves the
            // dependencies for: the one of the builder image
            $update = docker_exit_code([$run['php'], '/usr/bin/composer', 'update', '--prefer-lowest', '--prefer-stable', '-n', '--no-progress', ...LOWEST_INDIRECT_DEPENDENCIES, ...$constraints], workDir: $copy->builderDirectory());
            if (0 !== $update) {
                $exitCode = max($exitCode, $update);

                continue;
            }

            // The lowest versions predate the PHP of the builder: their own
            // deprecations say nothing of the packages, which the run with
            // the highest versions checks
            $exitCode = max($exitCode, docker_exit_code([$run['php'], 'vendor/bin/phpunit', '--do-not-fail-on-deprecation'], workDir: $copy->builderDirectory()));
        }
    }

    return $exitCode;
}

/**
 * The runs of phpunit_lowest() for a package: the PHP command of each, and the
 * constraints it adds to the ones of the package. One run on the PHP of the
 * builder, but for a package on Laravel: Laravel 12 does not support PHP 8.6,
 * it calls spl_object_hash(), whose deprecation fails the tests run in a
 * process of their own. Laravel 12 runs on the other PHP of the builder
 * (php_previous_version, in castor.php), Laravel 13 on its PHP, from 13.44,
 * the first one that supports PHP 8.6.
 *
 * @return list<array{php: string, constraints: list<string>}>
 */
function lowest_runs(Project $package): array
{
    $composer = json_decode((string) file_get_contents($package->directory().'/composer.json'), true, flags: \JSON_THROW_ON_ERROR);
    if (!isset($composer['require']['laravel/framework'])) {
        return [['php' => 'php', 'constraints' => []]];
    }

    return [
        ['php' => 'php'.variable('php_previous_version'), 'constraints' => ['laravel/framework:^12.0']],
        ['php' => 'php', 'constraints' => ['laravel/framework:^13.44']],
    ];
}

/**
 * The Castor tasks with phpstan.neon, then each project from its own
 * directory: PHPStan finds its classes through its composer.json and vendor/.
 * A project with a configuration of its own (phpstan.dist.neon...) gets it,
 * the others get tools/phpstan/project.neon over their PSR-4 directories.
 *
 * @param list<string> $project
 */
#[AsTask(description: 'Runs PHPStan', aliases: ['phpstan'])]
function phpstan(
    #[AsOption(description: 'The project to analyse, e.g. demos/symfony (repeatable, default: all, and the Castor tasks)', mode: InputOption::VALUE_IS_ARRAY | InputOption::VALUE_REQUIRED, autocomplete: 'project\complete_project_paths')]
    array $project = [],
): int {
    install_if_missing('phpstan');

    $command = ['phpstan', 'analyse', '--memory-limit=-1', '-v'];
    $exitCode = 0;

    if (!$project) {
        io()->section('Running PHPStan on the Castor tasks...');

        $exitCode = docker_exit_code($command, workDir: builder_path());
    }

    foreach (array_map(install_project_if_missing(...), select($project)) as $p) {
        io()->section("Running PHPStan on {$p->path}...");

        $projectCommand = $command;
        if (!$p->hasPhpstanConfiguration()) {
            $directories = $p->sourceDirectories();
            if (!$directories) {
                io()->comment('No PSR-4 directory to analyse.');

                continue;
            }

            $projectCommand = [...$command, '-c', builder_path('tools/phpstan/project.neon'), ...$directories];
        }

        // One cache per project: they share no class
        $c = context()->withData(['docker_compose_run_environment' => [
            'PHPSTAN_TMP_DIR' => builder_path('tools/phpstan/var/'.str_replace('/', '-', $p->path)),
        ]]);

        $exitCode = max($exitCode, docker_exit_code($projectCommand, $c, workDir: $p->builderDirectory()));
    }

    return $exitCode;
}

#[AsTask(description: 'Runs Security audit')]
function securityAudit(): int
{
    $exitCode = 0;

    foreach (array_map(install_project_if_missing(...), select([])) as $p) {
        io()->section("Auditing the dependencies of {$p->path}...");

        $exitCode = max($exitCode, docker_exit_code(['composer', 'audit'], workDir: $p->builderDirectory()));
    }

    return $exitCode;
}

/**
 * The advisories cargo-audit leaves out, each with the reason.
 */
const CARGO_AUDIT_IGNORED = [
    // The Marvin attack on rsa: it times a server that decrypts or signs
    // for an attacker, many times. `nativella ios` signs an app once, on the
    // machine of its developer. No rsa of the generation of cms 0.2 and
    // pkcs12 0.1 fixes it (see .github/dependabot.yml)
    'RUSTSEC-2023-0071',
];

/**
 * The crates of Cargo.lock against the advisories of RustSec, which
 * cargo-audit fetches into the cargo home: a vulnerability fails it, a
 * crate without a maintainer is only reported.
 */
#[AsTask(name: 'rust-audit', description: 'Checks the Rust crates of Cargo.lock against the advisories of RustSec')]
function rust_audit(): int
{
    io()->section('Auditing the crates of Cargo.lock...');

    $ignored = [];
    foreach (CARGO_AUDIT_IGNORED as $advisory) {
        array_push($ignored, '--ignore', $advisory);
    }

    return docker_exit_code([builder_path(cargo_audit()), 'audit', '--file', builder_path('Cargo.lock'), ...$ignored], workDir: builder_path());
}

/**
 * cargo-audit, for the platform of the builder, in tools/cargo-audit/bin/.
 *
 * @return string from the root of the repository
 */
function cargo_audit(): string
{
    [$target, $sha256] = CARGO_AUDIT_ARCHIVES[builder_platform()] ?? throw new \RuntimeException(\sprintf('cargo-audit has no archive for %s in CARGO_AUDIT_ARCHIVES.', builder_platform()));
    $binary = 'tools/cargo-audit/bin/cargo-audit-'.CARGO_AUDIT_VERSION;
    $root = variable('root_dir');

    if (!is_file("{$root}/{$binary}")) {
        $directory = \sprintf('cargo-audit-%s-v%s', $target, CARGO_AUDIT_VERSION);
        $archive = "{$root}/tools/cargo-audit/bin/cargo-audit.tgz";
        verified(\sprintf('https://github.com/rustsec/rustsec/releases/download/cargo-audit/v%s/%s.tgz', CARGO_AUDIT_VERSION, $directory), $archive, $sha256);
        run(['tar', 'xzf', $archive, '-C', \dirname($archive), '--strip-components=1', "{$directory}/cargo-audit"], context: context()->withQuiet());
        fs()->rename(\dirname($archive).'/cargo-audit', "{$root}/{$binary}");
        fs()->remove($archive);
    }

    return $binary;
}

#[AsTask(description: 'Fixes Coding Style', aliases: ['cs'])]
function cs(bool $dryRun = false): int
{
    install_if_missing('php-cs-fixer');

    io()->section('Running PHP CS Fixer...');

    if ($dryRun) {
        return docker_exit_code(['php-cs-fixer', 'fix', '--dry-run', '--diff'], workDir: builder_path());
    }

    return docker_exit_code(['php-cs-fixer', 'fix', '-v'], workDir: builder_path());
}

#[AsTask(description: 'Fixes Twig Coding Style', aliases: ['twig-cs'])]
function twigCs(bool $dryRun = false): int
{
    install_if_missing('twig-cs-fixer');

    io()->section('Running Twig CS Fixer...');

    if ($dryRun) {
        return docker_exit_code(['twig-cs-fixer'], workDir: builder_path());
    }

    return docker_exit_code(['twig-cs-fixer', '--fix'], workDir: builder_path());
}

/**
 * The crates of the workspace, built in the builder: its own target
 * directory, its own libphp; or the static PHP of "castor static-php:build"
 * with --static, as on macOS, in the static service.
 */
#[AsTask(description: 'Checks the Rust crates: format, Clippy and tests')]
function rust(
    #[AsOption(description: 'Link the static PHP of "castor static-php:build"')]
    bool $static = false,
): int {
    if ($static) {
        \static_php\build();
    }

    $c = context()->withData(['docker_compose_run_environment' => $static ? \static_php\environment() : \static_php\system_php_environment()], recursive: false);
    $service = $static ? \static_php\SERVICE : null;

    io()->section('Checking the format of the Rust code...');
    $fmt = docker_exit_code(['cargo', 'fmt', '--all', '--check'], $c, $service, workDir: builder_path());

    io()->section('Running Clippy...');
    $clippy = docker_exit_code(['cargo', 'clippy', '--workspace', '--all-targets', '--locked', '--', '-D', 'warnings'], $c, $service, workDir: builder_path());

    io()->section('Running the Rust tests...');
    $test = docker_exit_code(['cargo', 'test', '--workspace', '--locked'], $c, $service, workDir: builder_path());

    return max($fmt, $clippy, $test);
}

/**
 * Through the router, as a browser: the website on the root domain and www,
 * each demo on its own subdomain, without the native features. The requests
 * go to 127.0.0.1: the domains need not resolve.
 */
#[AsTask(description: 'Checks that the frontend serves the website and the demos (castor start first)')]
function frontend(): int
{
    $rootDomain = variable('root_domain');
    $port = get_worktree_ports(get_worktree_name())['https'];

    // The text a page must hold, if any
    $pages = [$rootDomain => 'Nativella', "www.{$rootDomain}" => 'Nativella'];
    foreach (demo_names() as $demo) {
        $pages["{$demo}.{$rootDomain}"] = null;
    }

    $exitCode = 0;
    foreach ($pages as $host => $text) {
        $url = 443 === $port ? "https://{$host}/" : "https://{$host}:{$port}/";

        try {
            $content = http_request('GET', $url, [
                'resolve' => [$host => '127.0.0.1'],
                // Self-signed, or signed by the local CA of mkcert
                'verify_host' => false,
                'verify_peer' => false,
            ])->getContent();
        } catch (HttpExceptionInterface $e) {
            io()->writeln("<error>✘</error> {$url}: {$e->getMessage()}");
            $exitCode = 1;

            continue;
        }

        if (null !== $text && !str_contains($content, $text)) {
            io()->writeln("<error>✘</error> {$url}: the page does not say \"{$text}\".");
            $exitCode = 1;

            continue;
        }

        io()->writeln("<info>✔</info> {$url}");
    }

    return $exitCode;
}

function install_if_missing(string $tool): void
{
    if (!is_dir(variable('root_dir')."/tools/{$tool}/vendor")) {
        install();
    }
}
