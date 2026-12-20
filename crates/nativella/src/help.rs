//! The help of the `nativella` command (main.rs): its commands, by platform,
//! then the options of each one. Words between backquotes are literals: the
//! help prints them in bold, without the backquotes. The colors show in a
//! terminal only, and never with NO_COLOR: anstream leaves them out.

use std::fmt::{self, Display, Formatter};

use anstyle::{AnsiColor, Color, Style};

/// A command of `nativella`.
pub struct Command {
    pub name: &'static str,
    group: Group,
    /// What it does, in the list of the commands.
    summary: &'static str,
    /// What follows the name, in its usage.
    arguments: &'static str,
    /// Its options, but `--help`, and what each one does.
    options: &'static [(&'static str, &'static str)],
    /// The paragraphs after its options.
    details: &'static [&'static str],
    /// Its page in the documentation, after DOCUMENTATION.
    page: &'static str,
}

#[derive(Clone, Copy, PartialEq)]
enum Group {
    Desktop,
    Mobile,
    Other,
}

pub const RUN: Command = Command {
    name: "run",
    group: Group::Desktop,
    summary: "Run a PHP project as a desktop application",
    arguments: "[<project-dir>]",
    options: &[],
    details: &[PROJECT_DIR],
    page: "getting-started/",
};

pub const BUILD: Command = Command {
    name: "build",
    group: Group::Desktop,
    summary: "Build a standalone executable of the project, an app on macOS",
    arguments: "[<project-dir>] [<options>]",
    options: &[OUTPUT, NO_PREPARE, LINK_KIT],
    details: &[PREPARED, EXTENSIONS],
    page: "building/",
};

pub const DEB: Command = Command {
    name: "deb",
    group: Group::Desktop,
    summary: "Build a Debian package of the project (Linux)",
    arguments: "[<project-dir>] [<options>]",
    options: &[OUTPUT, NO_PREPARE, LINK_KIT],
    details: &[PREPARED, EXTENSIONS],
    page: "building/#debian-packages",
};

pub const ANDROID: Command = Command {
    name: "android",
    group: Group::Mobile,
    summary: "Make an Android application (APK) of the project",
    arguments: "[<project-dir>] [<options>]",
    options: &[
        (
            "--key <pem>",
            "The key that signs the APK, rather than the debug key of this computer",
        ),
        OUTPUT,
        (
            "--template <apk>",
            "A template APK of your own, rather than the release's",
        ),
        NO_PREPARE,
        (
            "--qr",
            "Serve the APK on the local network, behind a QR code to scan with the phone",
        ),
    ],
    details: &[
        "The password of an encrypted key comes from `NATIVELLA_KEY_PASSWORD`.",
        PREPARED,
        TEMPLATE,
    ],
    page: "mobile/#building-an-apk",
};

pub const IOS: Command = Command {
    name: "ios",
    group: Group::Mobile,
    summary: "Make an iOS app of the project, for the simulator or devices",
    arguments: "[<project-dir>] [<options>]",
    options: &[
        (
            "--certificate <cer>",
            "The certificate that signs the app for devices, or a PKCS #12 file",
        ),
        (
            "--key <pem>",
            "The private key of the certificate, unless it is a PKCS #12 file",
        ),
        (
            "--profile <mobileprovision>",
            "The provisioning profile, which lets the app run on devices",
        ),
        OUTPUT,
        (
            "--template <zip>",
            "A template app of your own, rather than the release's",
        ),
        NO_PREPARE,
    ],
    details: &[
        "Without `--certificate`, the app is for the simulator. With it, the app is an IPA, for devices, and takes `--profile` too. The password of an encrypted key comes from `NATIVELLA_KEY_PASSWORD`, the one of a PKCS #12 file from `NATIVELLA_CERTIFICATE_PASSWORD`.",
        PREPARED,
        TEMPLATE,
    ],
    page: "mobile/#building-an-ios-app",
};

pub const IOS_CSR: Command = Command {
    name: "ios-csr",
    group: Group::Mobile,
    summary: "Make a private key and a certificate signing request, for iOS",
    arguments: "--name <name> --email <email>",
    options: &[
        ("--name <name>", "Your name, which the request carries"),
        (
            "--email <email>",
            "Your email address, which the request carries",
        ),
    ],
    details: &[
        "It writes the key and the request into the current directory, as Keychain Access makes them, the key encrypted with `NATIVELLA_KEY_PASSWORD` if it is set. The Apple Developer website then issues the certificate of `nativella ios --certificate` for the request.",
    ],
    page: "mobile/#for-devices",
};

pub const LICENSES: Command = Command {
    name: "licenses",
    group: Group::Other,
    summary: "Print the licenses of the software nativella contains",
    arguments: "",
    options: &[],
    details: &[],
    page: "building/#licenses",
};

pub const HELP: Command = Command {
    name: "help",
    group: Group::Other,
    summary: "Print the options of a command: `nativella help build`",
    arguments: "[<command>]",
    options: &[],
    details: &[],
    page: "",
};

const COMMANDS: &[Command] = &[RUN, BUILD, DEB, ANDROID, IOS, IOS_CSR, LICENSES, HELP];

/// The options of `nativella` itself.
const OPTIONS: &[(&str, &str)] = &[
    ("-h, --help", "Print this help"),
    ("-V, --version", "Print the version"),
];

/// What each command takes, after its options.
const COMMAND_OPTIONS: &[(&str, &str)] = &[("-h, --help", "Print this help")];

const OUTPUT: (&str, &str) = (
    "-o, --output <output>",
    "The path to write to, in dist/ by default",
);
const NO_PREPARE: (&str, &str) = (
    "--no-prepare",
    "Package the directory as it is, without preparing it with Composer",
);
const LINK_KIT: (&str, &str) = (
    "--link-kit <kit>",
    "A link kit of your own, its directory or its archive, rather than the release's",
);

const PROJECT_DIR: &str = "The project directory defaults to the current one.";
const PREPARED: &str = "The project directory defaults to the current one. The package holds a copy of it, prepared with Composer: the dependencies without the development ones, and the production environment of Symfony or Laravel.";
const EXTENSIONS: &str = "On Linux, a project that names its PHP extensions (`extra.nativella.extensions`) is linked with only them, from the link kit of the release, downloaded once into the cache directory.";
const TEMPLATE: &str = "The template is the one of the release of this version, downloaded once into the cache directory.";

const DOCUMENTATION: &str = "https://nativella.dev/docs/";

/// The width the help wraps its lines at.
const WIDTH: usize = 80;

const HEADER: Style = Style::new()
    .bold()
    .fg_color(Some(Color::Ansi(AnsiColor::Magenta)));
const LITERAL: Style = Style::new().bold();
const QUIET: Style = Style::new().dimmed();

/// The command named `name`.
pub fn find(name: &str) -> Option<&'static Command> {
    COMMANDS.iter().find(|command| command.name == name)
}

/// What `nativella`, `nativella --help` and `nativella help` print.
pub struct Overview;

impl Display for Overview {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let width = COMMANDS
            .iter()
            .map(|command| command.name)
            .chain(OPTIONS.iter().map(|(option, _)| *option))
            .map(str::len)
            .max()
            .unwrap_or_default();

        writeln!(
            f,
            "{HEADER}Nativella{HEADER:#} {QUIET}{}{QUIET:#}",
            env!("CARGO_PKG_VERSION")
        )?;
        writeln!(f, "{}", env!("CARGO_PKG_DESCRIPTION"))?;
        writeln!(f)?;
        writeln!(
            f,
            "{HEADER}Usage:{HEADER:#} {LITERAL}nativella{LITERAL:#} <command> [<project-dir>] [<options>]"
        )?;
        for (group, title) in [
            (Group::Desktop, "Desktop"),
            (Group::Mobile, "Mobile"),
            (Group::Other, "Other"),
        ] {
            writeln!(f)?;
            writeln!(f, "{HEADER}{title}{HEADER:#}")?;
            for command in COMMANDS.iter().filter(|command| command.group == group) {
                row(f, command.name, command.summary, width)?;
            }
        }
        writeln!(f)?;
        writeln!(f, "{HEADER}Options{HEADER:#}")?;
        for (option, what) in OPTIONS {
            row(f, option, what, width)?;
        }
        writeln!(f)?;
        write!(f, "{QUIET}Documentation:{QUIET:#} {DOCUMENTATION}")
    }
}

/// What `nativella help <command>` and `nativella <command> --help` print.
pub struct Help(pub &'static Command);

impl Display for Help {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let Self(command) = *self;
        let options = || command.options.iter().chain(COMMAND_OPTIONS);
        let width = options()
            .map(|(option, _)| flag(option).len())
            .max()
            .unwrap_or_default();

        wrap(f, command.summary, 0)?;
        writeln!(f, ".")?;
        writeln!(f)?;
        usage(f, command)?;
        writeln!(f)?;
        writeln!(f)?;
        writeln!(f, "{HEADER}Options{HEADER:#}")?;
        for (option, what) in options() {
            row(f, &flag(option), what, width)?;
        }
        for paragraph in command.details {
            writeln!(f)?;
            wrap(f, paragraph, 0)?;
            writeln!(f)?;
        }
        writeln!(f)?;
        write!(
            f,
            "{QUIET}Documentation:{QUIET:#} {DOCUMENTATION}{}",
            command.page
        )
    }
}

/// The usage of a command, as an argument it refuses recalls it, then
/// where its options are.
pub struct Usage(pub &'static Command);

impl Display for Usage {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let Self(command) = *self;

        usage(f, command)?;
        if command.options.is_empty() {
            return Ok(());
        }

        write!(
            f,
            "\n{LITERAL}nativella help {}{LITERAL:#} lists its options.",
            command.name
        )
    }
}

fn usage(f: &mut Formatter<'_>, command: &Command) -> fmt::Result {
    write!(
        f,
        "{HEADER}Usage:{HEADER:#} {LITERAL}nativella {}{LITERAL:#}",
        command.name
    )?;
    if command.arguments.is_empty() {
        return Ok(());
    }

    write!(f, " {}", command.arguments)
}

/// What a command `nativella` does not know answers.
pub struct Unknown<'a>(pub &'a str);

impl Display for Unknown<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Unknown command \"{}\": {LITERAL}nativella help{LITERAL:#} lists the commands.",
            self.0
        )
    }
}

/// An option as the help lists it: the long ones under the long name of
/// those that have a short one, as `-o, --output`.
fn flag(option: &str) -> String {
    if option.starts_with("--") {
        format!("    {option}")
    } else {
        option.to_owned()
    }
}

/// A command or an option, in bold, then what it does, in a column after
/// the widest of its list.
fn row(f: &mut Formatter<'_>, name: &str, what: &str, width: usize) -> fmt::Result {
    // The placeholder of an option, as <pem>, stays plain.
    let (literal, placeholder) = name
        .split_once(" <")
        .map_or((name, ""), |(literal, _)| (literal, &name[literal.len()..]));
    write!(
        f,
        "  {LITERAL}{literal}{LITERAL:#}{placeholder}{:padding$}",
        "",
        padding = width - name.len() + 2
    )?;
    wrap(f, what, width + 4)?;

    writeln!(f)
}

/// Writes `text` from the column `column`, wrapped at WIDTH, with its words
/// between backquotes in bold.
fn wrap(f: &mut Formatter<'_>, text: &str, column: usize) -> fmt::Result {
    let mut position = column;
    let mut literal = false;
    for (index, word) in text.split(' ').enumerate() {
        let length = word.chars().filter(|&character| character != '`').count();
        if index > 0 && position + 1 + length > WIDTH {
            write!(f, "\n{:column$}", "")?;
            position = column;
        } else if index > 0 {
            f.write_str(" ")?;
            position += 1;
        }
        for (index, part) in word.split('`').enumerate() {
            if index > 0 {
                literal = !literal;
                if literal {
                    write!(f, "{LITERAL}")?;
                } else {
                    write!(f, "{LITERAL:#}")?;
                }
            }
            f.write_str(part)?;
        }
        position += length;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The help as a terminal without colors shows it.
    fn plain(help: impl Display) -> String {
        anstream::adapter::strip_str(&help.to_string()).to_string()
    }

    #[test]
    fn the_help_fits_in_a_terminal() {
        let helps = std::iter::once(plain(Overview))
            .chain(COMMANDS.iter().map(|command| plain(Help(command))));
        for help in helps {
            for line in help.lines() {
                assert!(
                    line.chars().count() <= WIDTH,
                    "This line is wider than {WIDTH} columns:\n{line}"
                );
                assert!(!line.contains('`'), "This line keeps a backquote:\n{line}");
            }
        }
    }

    #[test]
    fn the_overview_lists_every_command() {
        let overview = plain(Overview);

        for command in COMMANDS {
            assert!(
                overview.contains(&format!("\n  {} ", command.name)),
                "The overview does not list {}.",
                command.name
            );
        }
    }

    #[test]
    fn a_command_recalls_its_usage() {
        assert_eq!(
            plain(Usage(&BUILD)),
            "Usage: nativella build [<project-dir>] [<options>]\nnativella help build lists its options."
        );
        assert_eq!(plain(Usage(&LICENSES)), "Usage: nativella licenses");
    }

    #[test]
    fn the_text_wraps_at_the_width() {
        let text = format!("{} `literal`", "word ".repeat(20).trim_end());
        let wrapped = plain(Wrapped(&text, 4));

        assert_eq!(
            wrapped,
            format!(
                "    {}\n    {}",
                "word ".repeat(15).trim_end(),
                "word word word word word literal"
            )
        );
    }

    struct Wrapped<'a>(&'a str, usize);

    impl Display for Wrapped<'_> {
        fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
            write!(f, "{:1$}", "", self.1)?;
            wrap(f, self.0, self.1)
        }
    }
}
