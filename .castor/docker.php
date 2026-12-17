<?php

namespace docker;

use Castor\Attribute\AsArgsAfterOptionEnd;
use Castor\Attribute\AsOption;
use Castor\Attribute\AsTask;
use Castor\Context;
use Symfony\Component\Console\Completion\CompletionInput;
use Symfony\Component\Console\Input\InputOption;
use Symfony\Component\Process\Exception\ExceptionInterface;
use Symfony\Component\Process\ExecutableFinder;
use Symfony\Component\Process\Process;
use Symfony\Contracts\HttpClient\Exception\ExceptionInterface as HttpExceptionInterface;

use function Castor\capture;
use function Castor\context;
use function Castor\finder;
use function Castor\fs;
use function Castor\http_client;
use function Castor\io;
use function Castor\open;
use function Castor\run;
use function Castor\variable;
use function worktree\get_worktree_name;
use function worktree\get_worktree_ports;

/** @return array<string, array{env: string, default: int, label: string}> */
function get_port_specs(): array
{
    return [
        'http' => ['env' => 'PROJECT_HTTP_PORT',  'default' => 80,   'label' => 'HTTP'],
        'https' => ['env' => 'PROJECT_HTTPS_PORT', 'default' => 443,  'label' => 'HTTPS'],
        'admin' => ['env' => 'PROJECT_ADMIN_PORT', 'default' => 8080, 'label' => 'Traefik admin'],
    ];
}

#[AsTask(description: 'Displays some help and available urls for the current project', namespace: '')]
function about(): void
{
    io()->title('About this project');

    io()->comment('Run <comment>castor</comment> to display all available commands.');
    io()->comment('Run <comment>castor about</comment> to display this project help.');
    io()->comment('Run <comment>castor help [command]</comment> to display Castor help.');

    io()->section('Available URLs for this project:');

    $urls = [variable('root_domain'), ...variable('extra_domains')];

    $worktreeName = get_worktree_name();
    $adminPort = get_worktree_ports($worktreeName)['admin'];

    try {
        $routers = http_client()
            ->request('GET', \sprintf('http://%s:%d/api/http/routers', variable('root_domain'), $adminPort))
            ->toArray()
        ;
        $projectName = variable('project_name');
        foreach ($routers as $router) {
            if (!preg_match("{^{$projectName}-(.*)@docker$}", $router['name'])) {
                continue;
            }
            if ("frontend-{$projectName}" === $router['service']) {
                continue;
            }
            if (!preg_match('{^Host\(`(?P<hosts>.*)`\)$}', $router['rule'], $matches)) {
                continue;
            }
            $hosts = explode('`) || Host(`', $matches['hosts']);
            $urls = [...$urls, ...$hosts];
        }
    } catch (HttpExceptionInterface) {
    }

    $httpsPort = get_worktree_ports($worktreeName)['https'];
    $formatUrl = static function (string $host) use ($httpsPort): string {
        return 443 === $httpsPort ? "https://{$host}" : "https://{$host}:{$httpsPort}";
    };

    io()->listing(array_map($formatUrl, array_unique($urls)));
}

#[AsTask(description: 'Opens the project in your browser', namespace: '', aliases: ['open'])]
function open_project(): void
{
    open('https://'.variable('root_domain'));
}

#[AsTask(description: 'Builds the infrastructure', aliases: ['build'])]
function build(
    #[AsOption(description: 'The service to build (default: all services but android and static)', autocomplete: 'docker\complete_service_names')]
    ?string $service = null,
    ?string $profile = null,
): void {
    generate_certificates(force: false);

    io()->title('Building infrastructure');

    if ($profile) {
        $command = ['--profile', $profile];
    } elseif ($service) {
        $command = ['--profile', '*'];
    } else {
        // Not the android service, which weighs several gigabytes, nor the
        // static one: the Android build and the static PHP build them
        $command = ['--profile', 'default', '--profile', 'builder'];
    }

    $command[] = 'build';

    if ($service) {
        $command[] = $service;
    }

    docker_compose($command);
}

/**
 * @param list<string> $profiles
 */
#[AsTask(description: 'Builds and starts the infrastructure', aliases: ['up'])]
function up(
    #[AsOption(description: 'The service to start (default: all services)', autocomplete: 'docker\complete_service_names')]
    ?string $service = null,
    #[AsOption(mode: InputOption::VALUE_IS_ARRAY | InputOption::VALUE_REQUIRED)]
    array $profiles = [],
): void {
    if (!$service && !$profiles) {
        io()->title('Starting infrastructure');
    }

    $command = ['up', '--detach', '--wait', '--no-build'];

    if ($service) {
        $command[] = $service;
    }

    try {
        docker_compose($command, profiles: $profiles);
    } catch (ExceptionInterface $e) {
        io()->error('An error occurred while starting the infrastructure.');
        io()->note('Did you forget to run "castor docker:build"?');
        io()->note('Or you forget to login to the registry?');

        throw $e;
    }
}

/**
 * @param list<string> $profiles
 */
#[AsTask(description: 'Stops the infrastructure', aliases: ['stop'])]
function stop(
    #[AsOption(description: 'The service to stop (default: all services)', autocomplete: 'docker\complete_service_names')]
    ?string $service = null,
    #[AsOption(mode: InputOption::VALUE_IS_ARRAY | InputOption::VALUE_REQUIRED)]
    array $profiles = [],
): void {
    if (!$service || !$profiles) {
        io()->title('Stopping infrastructure');
    }

    $command = ['stop'];

    if ($service) {
        $command[] = $service;
    }

    docker_compose($command, profiles: $profiles);
}

/**
 * @param list<string> $params
 */
#[AsTask(description: 'Opens a shell (bash) or proxy any command to the builder container', aliases: ['builder'])]
function builder(
    #[AsOption(description: 'Run it in another service built from the builder image, e.g. static (the CI reads the version of its Rust)', autocomplete: 'docker\complete_service_names')]
    ?string $service = null,
    #[AsArgsAfterOptionEnd]
    array $params = [],
): int {
    $context = context()->withEnvironment($_ENV + $_SERVER);

    return (int) docker_compose_run($params, $context, $service)->getExitCode();
}

/**
 * @param list<string> $profiles
 */
#[AsTask(description: 'Displays infrastructure logs', aliases: ['logs'])]
function logs(
    ?string $service = null,
    #[AsOption(mode: InputOption::VALUE_IS_ARRAY | InputOption::VALUE_REQUIRED)]
    array $profiles = [],
): void {
    $command = ['logs', '-f', '--tail', '150'];

    if ($service) {
        $command[] = $service;
    }

    docker_compose($command, c: context()->withTty(), profiles: $profiles);
}

#[AsTask(description: 'Lists containers status', aliases: ['ps'])]
function ps(bool $ports = false): void
{
    $command = [
        'ps',
        '--format', 'table {{.Name}}\t{{.Image}}\t{{.Status}}\t{{.RunningFor}}\t{{.Command}}',
        '--no-trunc',
    ];

    if ($ports) {
        $command[2] .= '\t{{.Ports}}';
    }

    docker_compose($command, profiles: ['*']);

    if (!$ports) {
        io()->comment('You can use the "--ports" option to display ports.');
    }
}

#[AsTask(description: 'Cleans the infrastructure (remove container, volume, networks)', aliases: ['destroy'])]
function destroy(
    #[AsOption(description: 'Force the destruction without confirmation', shortcut: 'f')]
    bool $force = false,
): void {
    io()->title('Destroying infrastructure');

    if (!$force) {
        io()->warning('This will permanently remove all containers, volumes, networks... created for this project.');
        io()->note('You can use the --force option to avoid this confirmation.');
        if (!io()->confirm('Are you sure?', false)) {
            io()->comment('Aborted.');

            return;
        }
    }

    docker_compose(['down', '--remove-orphans', '--volumes', '--rmi=local'], profiles: ['*']);

    $files = finder()
        ->in(variable('root_dir').'/infrastructure/docker/services/router/certs/')
        ->name('*.pem')
        ->files()
    ;
    fs()->remove($files);
}

#[AsTask(description: 'Generates SSL certificates (with mkcert if available or self-signed if not)')]
function generate_certificates(
    #[AsOption(description: 'Force the certificates re-generation without confirmation', shortcut: 'f')]
    bool $force = false,
): void {
    $sslDir = variable('root_dir').'/infrastructure/docker/services/router/certs';

    if (file_exists("{$sslDir}/cert.pem") && !$force) {
        io()->comment('SSL certificates already exists.');
        io()->note('Run "castor docker:generate-certificates --force" to generate new certificates.');

        return;
    }

    io()->title('Generating SSL certificates');

    if ($force) {
        if (file_exists($f = "{$sslDir}/cert.pem")) {
            io()->comment('Removing existing certificates in infrastructure/docker/services/router/certs/*.pem.');
            unlink($f);
        }

        if (file_exists($f = "{$sslDir}/key.pem")) {
            unlink($f);
        }
    }

    $finder = new ExecutableFinder();
    $mkcert = $finder->find('mkcert');

    if ($mkcert) {
        $pathCaRoot = capture(['mkcert', '-CAROOT']);

        if (!is_dir($pathCaRoot)) {
            io()->warning('You must have mkcert CA Root installed on your host with "mkcert -install" command.');

            return;
        }

        $rootDomain = variable('root_domain');

        run([
            'mkcert',
            '-cert-file', "{$sslDir}/cert.pem",
            '-key-file', "{$sslDir}/key.pem",
            $rootDomain,
            "*.{$rootDomain}",
            ...variable('extra_domains'),
        ]);

        io()->success('Successfully generated SSL certificates with mkcert.');

        if ($force) {
            io()->note('Please restart the infrastructure to use the new certificates with "castor up" or "castor start".');
        }

        return;
    }

    // Self-signed, for ten years
    fs()->mkdir($sslDir);
    run([
        'openssl', 'req', '-x509', '-sha256', '-newkey', 'rsa:4096',
        '-keyout', "{$sslDir}/key.pem",
        '-out', "{$sslDir}/cert.pem",
        '-days', '3650', '-nodes',
        '-config', variable('root_dir').'/infrastructure/docker/services/router/openssl.cnf',
    ], context: context()->withQuiet());

    io()->success('Successfully generated self-signed SSL certificates in infrastructure/docker/services/router/certs/*.pem.');
    io()->comment('Consider installing mkcert to generate locally trusted SSL certificates and run "castor docker:generate-certificates --force".');

    if ($force) {
        io()->note('Please restart the infrastructure to use the new certificates with "castor up" or "castor start".');
    }
}

/**
 * What the compose files read, the build arguments of the images among it:
 * the Tauri command of the android image is the one of .castor/mobile.php,
 * for Linux x86_64, the platform of that image.
 *
 * @return array<string, string>
 */
function get_compose_environment(Context $c): array
{
    $domains = [$c['root_domain'], ...$c['extra_domains']];
    $domains = '`'.implode('`) || Host(`', $domains).'`';

    return [
        'PROJECT_NAME' => $c['project_name'],
        'PROJECT_ROOT_DOMAIN' => $c['root_domain'],
        'PROJECT_DOMAINS' => $domains,
        'USER_ID' => $c['user_id'],
        'PHP_PREVIOUS_VERSION' => $c['php_previous_version'],
        'PHP_VERSION' => $c['php_version'],
        'REGISTRY' => $c['registry'] ?? '',
        'TAURI_CLI_SHA256' => \mobile\TAURI_CLI_ARCHIVES['linux-x86_64'][1],
        'TAURI_CLI_VERSION' => \mobile\TAURI_CLI_VERSION,
    ];
}

/**
 * @param list<string> $subCommand
 * @param list<string> $profiles
 */
function docker_compose(array $subCommand, ?Context $c = null, array $profiles = []): Process
{
    $c ??= context();
    $profiles = $profiles ?: ['default'];

    $c = $c->withEnvironment(get_compose_environment($c));

    $worktreeName = get_worktree_name();
    if ($worktreeName) {
        $ports = get_worktree_ports($worktreeName);
        $portsEnv = [];
        foreach (get_port_specs() as $key => $spec) {
            $portsEnv[$spec['env']] = (string) $ports[$key];
        }
        $c = $c->withEnvironment($portsEnv);
    }

    $command = [
        'docker',
        'compose',
        '-p', $c['project_name'],
    ];
    foreach ($profiles as $profile) {
        $command[] = '--profile';
        $command[] = $profile;
    }

    foreach ($c['docker_compose_files'] as $file) {
        $command[] = '-f';
        $command[] = $c['root_dir'].'/infrastructure/docker/'.$file;
    }

    $command = array_merge($command, $subCommand);

    return run($command, context: $c);
}

/**
 * @param list<string> $params
 */
function docker_compose_run(
    array $params,
    ?Context $c = null,
    ?string $service = null,
    bool $noDeps = true,
    ?string $workDir = null,
    bool $portMapping = false,
): Process {
    $c ??= context();

    if ($c['run_on_host']) {
        return run_on_host($params, $c, $workDir);
    }

    $service ??= $c['docker_compose_run_service'];

    $command = [
        'run',
        '--rm',
        '--quiet',
    ];

    if ($noDeps) {
        $command[] = '--no-deps';
    }

    if ($portMapping) {
        $command[] = '--service-ports';
    }

    if (null !== $workDir) {
        $command[] = '-w';
        $command[] = $workDir;
    }

    // The values through the environment of docker compose, which passes them
    // on: not in its arguments, which every process of the machine can read
    // (GITHUB_TOKEN)
    foreach (array_keys($c['docker_compose_run_environment']) as $key) {
        $command[] = '-e';
        $command[] = $key;
    }
    $c = $c->withEnvironment($c['docker_compose_run_environment']);

    if (0 === \count($params)) {
        $params = ['bash'];
        $c = $c->toInteractive();
    } else {
        $c = $c->withTty(false)->withPty(false)->withInput(\STDIN)->withAllowFailure();
        $params = array_map(escapeshellarg(...), $params);
    }

    $command[] = $service;
    $command[] = '/bin/bash';
    $command[] = '-c';
    $command[] = implode(' ', $params);

    return docker_compose($command, c: $c, profiles: ['*']);
}

/**
 * Where $path, from the root of the repository, is for the commands of
 * docker_compose_run(): in the builder, or on the host in the host context.
 */
function builder_path(string $path = ''): string
{
    $root = context()['run_on_host'] ? variable('root_dir') : '/var/www';

    return rtrim("{$root}/{$path}", '/');
}

/**
 * The platform of the commands of docker_compose_run(), as static-php-cli
 * names its downloads and the releases name their files: the builder runs
 * Linux on the architecture of the host.
 */
function builder_platform(): string
{
    $os = context()['run_on_host'] ? strtolower(\PHP_OS_FAMILY) : 'linux';
    $arch = match (php_uname('m')) {
        'aarch64', 'arm64' => 'aarch64',
        'amd64', 'x86_64' => 'x86_64',
        default => throw new \RuntimeException(\sprintf('Unsupported architecture: %s.', php_uname('m'))),
    };

    return ('darwin' === $os ? 'macos' : $os).'-'.$arch;
}

/**
 * What docker_compose_run() runs in the builder, run on the host instead:
 * $workDir comes from builder_path().
 *
 * @param list<string> $params
 */
function run_on_host(array $params, Context $c, ?string $workDir): Process
{
    if ([] === $params) {
        throw new \RuntimeException('The host context has no builder to open a shell in: run the command on the host.');
    }

    $c = $c
        ->withWorkingDirectory($workDir ?? $c['root_dir'])
        ->withEnvironment($c['docker_compose_run_environment'])
        ->withAllowFailure()
    ;

    return run($params, context: $c);
}

/**
 * What a command of docker_compose_run() prints, trimmed: throws when it
 * fails, as an empty answer would pass for one.
 *
 * @param list<string> $params
 */
function capture_in_builder(array $params, ?string $service = null): string
{
    $process = docker_compose_run($params, context()->withQuiet(), $service);
    if (!$process->isSuccessful()) {
        throw new \RuntimeException(\sprintf('"%s" failed: %s', implode(' ', $params), trim($process->getErrorOutput())));
    }

    return trim($process->getOutput());
}

/**
 * Runs a command with docker_compose_run(), and throws when it fails.
 *
 * @param list<string>          $params
 * @param array<string, string> $environment
 */
function run_in_builder(array $params, ?string $workDir = null, array $environment = [], ?string $service = null): void
{
    $c = context();
    $c = $c->withData(['docker_compose_run_environment' => [...$c['docker_compose_run_environment'], ...$environment]], recursive: false);

    if (0 !== docker_exit_code($params, $c, $service, workDir: $workDir ?? builder_path())) {
        throw new \RuntimeException(\sprintf('"%s" failed.', implode(' ', $params)));
    }
}

/**
 * @param list<string> $params
 */
function docker_exit_code(
    array $params,
    ?Context $c = null,
    ?string $service = null,
    bool $noDeps = true,
    ?string $workDir = null,
): int {
    $c = ($c ?? context())->withAllowFailure();

    $process = docker_compose_run(
        params: $params,
        c: $c,
        service: $service,
        noDeps: $noDeps,
        workDir: $workDir,
    );

    return $process->getExitCode() ?? 0;
}

/**
 * Pushes the build cache of every service declaring a `cache_from` to the
 * registry, so that the CI builds the images from it.
 */
#[AsTask(description: 'Push images cache to the registry', namespace: 'docker', name: 'push', aliases: ['push'])]
function push(bool $dryRun = false): void
{
    $registry = variable('registry');

    if (!$registry) {
        throw new \RuntimeException('You must define a registry to push images.');
    }

    // Only services with a cache_from can push their build cache back to the registry.
    $cacheFroms = array_filter(array_map(
        static fn (array $config) => $config['build']['cache_from'][0] ?? null,
        get_services(),
    ));

    $c = context()
        ->withEnvironment(get_compose_environment(context()))
        ->withWorkingDirectory(variable('root_dir').'/infrastructure/docker')
    ;

    $command = ['docker', 'buildx', 'bake'];

    foreach ($c['docker_compose_files'] as $file) {
        $command[] = '-f';
        $command[] = $file;
    }

    foreach ($cacheFroms as $service => $cacheFrom) {
        $command[] = '--set';
        $command[] = "{$service}.cache-to={$cacheFrom},mode=max";
    }

    if ($dryRun) {
        $command[] = '--print';
    }

    run([...$command, ...array_keys($cacheFroms)], context: $c);
}

/**
 * @return array<string, array{image?: string, profiles?: list<string>, build: array{context: string, dockerfile?: string, cache_from?: list<string>, target?: string}}>
 */
function get_services(?string $profile = null): array
{
    $services = json_decode(
        docker_compose(
            ['config', '--format', 'json'],
            context()->withQuiet(),
            profiles: ['*'],
        )->getOutput(),
        true,
        flags: \JSON_THROW_ON_ERROR,
    )['services'];

    if (null === $profile) {
        return $services;
    }

    // Docker compose cannot get the services config for a given profile if one of
    // these services depends on another service in another profile.
    // So we find all services, in all profiles, and manually filter the one
    // that has the given profile, then we stop it
    return array_filter($services, static fn ($service) => \in_array($profile, $service['profiles'] ?? [], true));
}

/**
 * @return list<string>
 */
function get_service_names(?string $profile = null): array
{
    return array_keys(get_services($profile));
}

/**
 * Autocompletion of the --service options.
 *
 * @return list<string>
 */
function complete_service_names(CompletionInput $input): array
{
    return get_service_names();
}

#[AsTask(description: 'Displays the ports allocated for the current project', namespace: 'docker')]
function ports(): void
{
    $project = variable('project_name');
    $domain = variable('root_domain');
    $name = get_worktree_name();
    $ports = get_worktree_ports($name);

    io()->title('Ports');
    $list = [['Project' => $project]];
    foreach (get_port_specs() as $key => $spec) {
        $scheme = 'admin' === $key ? 'http' : $key;
        $host = 'admin' === $key ? 'localhost' : $domain;
        $list[] = [$spec['label'] => "{$scheme}://{$host}:{$ports[$key]}"];
    }

    if ($name) {
        array_unshift($list, ['Worktree' => $name]);
    }

    io()->definitionList(...$list);
}
