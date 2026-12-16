<?php

namespace Nativella\Website;

use Tempest\Highlight\Highlighter;
use Twig\Environment;
use Twig\Loader\FilesystemLoader;

/**
 * Builds the landing page, from the Twig templates of templates/. Zensical
 * builds the documentation under it, into docs/: see zensical.yml.
 */
final readonly class Site
{
    public const string REPOSITORY = 'https://github.com/lyrixx/nativella';

    /**
     * The pages next to the landing page, at the root of the site, so that
     * their relative links resolve as the landing page's do.
     */
    private const array PAGES = [
        'privacy.html' => 'privacy.html.twig',
        'legal.html' => 'legal.html.twig',
        'platforms.html' => 'platforms.html.twig',
        'macos.html' => 'macos.html.twig',
        'linux.html' => 'linux.html.twig',
        'windows.html' => 'windows.html.twig',
        'android.html' => 'android.html.twig',
        'ios.html' => 'ios.html.twig',
        'frameworks.html' => 'frameworks.html.twig',
        'symfony.html' => 'symfony.html.twig',
        'laravel.html' => 'laravel.html.twig',
        'plain-php.html' => 'plain-php.html.twig',
    ];

    public function __construct(
        private string $projectDir,
        private string $websiteDir,
        private string $outputDir,
        /** Where the site is published, with a trailing slash. */
        private string $siteUrl,
    ) {
    }

    public function build(): void
    {
        $twig = new Environment(new FilesystemLoader($this->websiteDir.'/templates'), [
            'strict_variables' => true,
        ]);
        $twig->addExtension(new TwigExtension($this->websiteDir.'/assets', new Highlighter()));
        $twig->addGlobal('site', new SiteInfo(
            repository: self::REPOSITORY,
            url: $this->siteUrl,
            version: $this->version(),
        ));

        Filesystem::remove($this->outputDir);
        Filesystem::copy($this->websiteDir.'/assets', $this->outputDir.'/assets');
        // GitHub Pages: serve the files as they are.
        Filesystem::write($this->outputDir.'/.nojekyll', '');
        Filesystem::write($this->outputDir.'/index.html', $twig->render('home.html.twig', [
            'architecture' => $this->architectureDiagram(),
        ]));
        foreach (self::PAGES as $page => $template) {
            Filesystem::write($this->outputDir.'/'.$page, $twig->render($template));
        }
    }

    /**
     * The diagram of docs/how-it-works.md, inlined in the landing page so that
     * it follows the theme of the page.
     */
    private function architectureDiagram(): string
    {
        $svg = Filesystem::read($this->projectDir.'/docs/images/architecture.svg');

        return trim(Regex::replace('/^<\?xml[^>]*>\s*/', '', $svg));
    }

    /**
     * The version of the workspace, from the root Cargo.toml.
     */
    private function version(): string
    {
        $manifest = Filesystem::read($this->projectDir.'/Cargo.toml');
        if (!preg_match('/^\[workspace\.package\][^\[]*^version\s*=\s*"([^"]+)"/ms', $manifest, $matches)) {
            throw new \RuntimeException('The root Cargo.toml has no [workspace.package] version.');
        }

        return $matches[1];
    }
}
