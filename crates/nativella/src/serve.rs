//! `nativella android --qr`: serves the APK on the local network, behind a
//! QR code in the terminal, for a phone to install it without a cable.
//!
//! The server answers the URL of the QR code only, whose path holds a random
//! token: the others on the network cannot guess it. It serves until the
//! command is stopped, as a phone may download the APK more than once.

use std::fmt::Write as _;
use std::fs::File;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{IpAddr, Ipv4Addr, TcpListener, TcpStream, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use qrcodegen::{QrCode, QrCodeEcc};

/// How long a phone may take to send its request.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
/// How long one write of the APK may wait for the phone.
const WRITE_TIMEOUT: Duration = Duration::from_secs(60);
/// The longest request line and headers read.
const REQUEST_LIMIT: u64 = 8 * 1024;
/// The white margin around the code, in modules, that readers need.
const QUIET_ZONE: i32 = 4;

/// Serves `apk` until the command is stopped. Returns only on an error.
pub fn serve(apk: &Path) -> io::Result<()> {
    let address = local_address()?;
    let listener = TcpListener::bind((Ipv4Addr::UNSPECIFIED, 0))?;
    let port = listener.local_addr()?.port();
    let file_name = file_name(apk);
    let path = format!("/{}/{file_name}", token()?);
    let url = format!("http://{address}:{port}{path}");

    eprintln!(
        "\nScan this code with an Android phone on the same network, and open the link to install the application:\n"
    );
    print!(
        "{}",
        render(&QrCode::encode_text(&url, QrCodeEcc::Low).map_err(io::Error::other)?)
    );
    println!("\n{url}\n");
    eprintln!(
        "The phone asks to allow its browser to install applications, the first time. A firewall on this computer may keep the phone out: let it in on port {port}. Stop with Ctrl-C."
    );

    let served = Arc::new(Served {
        apk: apk.to_owned(),
        path,
        file_name,
    });
    for stream in listener.incoming() {
        let stream = match stream {
            Ok(stream) => stream,
            Err(error) => {
                eprintln!("Warning: cannot accept a connection: {error}.");
                continue;
            }
        };
        let served = Arc::clone(&served);
        thread::spawn(move || {
            let peer = stream.peer_addr().ok();
            match served.answer(stream) {
                Ok(true) => match peer {
                    Some(peer) => eprintln!("Sent {} to {}.", served.file_name, peer.ip()),
                    None => eprintln!("Sent {}.", served.file_name),
                },
                Ok(false) => {}
                Err(error) => eprintln!("Warning: the download stopped: {error}."),
            }
        });
    }

    Ok(())
}

/// The address of this computer on the local network: the one it would
/// reach the Internet from. Connecting a UDP socket sends nothing.
fn local_address() -> io::Result<IpAddr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
    let address = socket
        // TEST-NET-1, which no one answers.
        .connect((Ipv4Addr::new(192, 0, 2, 1), 9))
        .and_then(|()| socket.local_addr())
        .map(|address| address.ip())
        .ok()
        .filter(|address| !address.is_loopback() && !address.is_unspecified());

    address.ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotConnected,
            "This computer is on no network: the phone downloads the APK over the local network.",
        )
    })
}

/// A random path segment, which no one on the network can guess.
fn token() -> io::Result<String> {
    let mut bytes = [0; 8];
    getrandom::fill(&mut bytes).map_err(io::Error::other)?;

    Ok(bytes.iter().fold(String::new(), |mut token, byte| {
        let _ = write!(token, "{byte:02x}");
        token
    }))
}

/// The name of `apk`, safe in a URL and a header.
fn file_name(apk: &Path) -> String {
    let stem: String = apk
        .file_stem()
        .map(|stem| stem.to_string_lossy())
        .unwrap_or_default()
        .chars()
        .map(|character| match character {
            'a'..='z' | 'A'..='Z' | '0'..='9' | '.' | '-' | '_' => character,
            _ => '-',
        })
        .collect();

    match stem.trim_matches(['-', '.']) {
        "" => "app.apk".to_owned(),
        stem => format!("{stem}.apk"),
    }
}

/// `code` for a terminal, two modules a character, black on white whatever
/// the colors of the terminal, with its quiet zone.
fn render(code: &QrCode) -> String {
    let size = code.size();
    let dark = |x: i32, y: i32| code.get_module(x, y);
    let mut text = String::new();
    for y in (-QUIET_ZONE..size + QUIET_ZONE).step_by(2) {
        text.push_str("\x1b[30;107m");
        for x in -QUIET_ZONE..size + QUIET_ZONE {
            text.push(match (dark(x, y), dark(x, y + 1)) {
                (true, true) => '█',
                (true, false) => '▀',
                (false, true) => '▄',
                (false, false) => ' ',
            });
        }
        text.push_str("\x1b[0m\n");
    }

    text
}

/// What the server serves.
struct Served {
    apk: PathBuf,
    /// The path of the URL, with its token.
    path: String,
    file_name: String,
}

impl Served {
    /// Answers the request on `stream`: the APK to a `GET` of its path, a
    /// 404 to anything else. Returns whether it sent the APK. A connection
    /// that sends no request is closed without a word: browsers open some
    /// ahead of time, and leave them.
    fn answer(&self, mut stream: TcpStream) -> io::Result<bool> {
        stream.set_read_timeout(Some(REQUEST_TIMEOUT))?;
        stream.set_write_timeout(Some(WRITE_TIMEOUT))?;
        let Ok(request) = read_request(&stream) else {
            return Ok(false);
        };

        let mut parts = request.split_whitespace();
        let (method, target) = (parts.next(), parts.next());
        if method.is_none() {
            return Ok(false);
        }
        let head = method == Some("HEAD");
        if !(head || method == Some("GET")) || target != Some(self.path.as_str()) {
            stream.write_all(
                b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            )?;
            return Ok(false);
        }

        let mut apk = File::open(&self.apk)?;
        let length = apk.metadata()?.len();
        write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Type: application/vnd.android.package-archive\r\nContent-Length: {length}\r\nContent-Disposition: attachment; filename=\"{}\"\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
            self.file_name
        )?;
        if head {
            return Ok(false);
        }
        io::copy(&mut apk, &mut stream)?;
        stream.flush()?;

        Ok(true)
    }
}

/// The request line on `stream`, after which it reads the headers, which say
/// nothing the answer depends on.
fn read_request(stream: &TcpStream) -> io::Result<String> {
    let mut reader = BufReader::new(stream.take(REQUEST_LIMIT));
    let mut request = String::new();
    reader.read_line(&mut request)?;
    let mut header = String::new();
    while reader.read_line(&mut header)? > 2 {
        header.clear();
    }

    Ok(request)
}

#[cfg(test)]
mod tests {
    use std::net::SocketAddr;

    use super::*;

    #[test]
    fn a_code_drawn_for_a_terminal() {
        let code = QrCode::encode_text(
            "http://192.168.1.23:41235/0123456789abcdef/notes.apk",
            QrCodeEcc::Low,
        )
        .unwrap();

        let text = render(&code);

        // Back to modules: each character is two of them, its top and its
        // bottom.
        let size = code.size();
        let width = (size + 2 * QUIET_ZONE) as usize;
        let rows: Vec<Vec<char>> = text
            .lines()
            .map(|line| {
                line.trim_start_matches("\x1b[30;107m")
                    .trim_end_matches("\x1b[0m")
                    .chars()
                    .collect()
            })
            .collect();
        assert_eq!(rows.len(), width.div_ceil(2));
        for (row, characters) in rows.iter().enumerate() {
            assert_eq!(characters.len(), width);
            for (column, character) in characters.iter().enumerate() {
                let x = column as i32 - QUIET_ZONE;
                let y = 2 * row as i32 - QUIET_ZONE;
                let (top, bottom) = match character {
                    '█' => (true, true),
                    '▀' => (true, false),
                    '▄' => (false, true),
                    ' ' => (false, false),
                    other => panic!("Unexpected character {other:?}."),
                };
                assert_eq!(top, code.get_module(x, y), "({x}, {y})");
                assert_eq!(bottom, code.get_module(x, y + 1), "({x}, {})", y + 1);
            }
        }
        // The quiet zone is white.
        assert!(rows[0].iter().all(|character| *character == ' '));
        assert!(
            rows[rows.len() - 1]
                .iter()
                .all(|character| *character == ' ')
        );
    }

    #[test]
    fn file_names() {
        assert_eq!(file_name(Path::new("dist/notes.apk")), "notes.apk");
        assert_eq!(
            file_name(Path::new("dist/Mes notes é.apk")),
            "Mes-notes.apk"
        );
        assert_eq!(file_name(Path::new("dist/notes")), "notes.apk");
        assert_eq!(file_name(Path::new("dist/笔记.apk")), "app.apk");
        assert_eq!(file_name(Path::new("/")), "app.apk");
    }

    #[test]
    fn tokens() {
        let token = token().unwrap();

        assert_eq!(token.len(), 16);
        assert!(token.chars().all(|character| character.is_ascii_hexdigit()));
        assert_ne!(token, super::token().unwrap());
    }

    fn get(address: SocketAddr, request: &str) -> Vec<u8> {
        let mut stream = TcpStream::connect(address).unwrap();
        stream.write_all(request.as_bytes()).unwrap();
        stream.shutdown(std::net::Shutdown::Write).unwrap();
        let mut response = Vec::new();
        stream.read_to_end(&mut response).unwrap();

        response
    }

    #[test]
    fn what_the_server_answers() {
        let apk = Path::new(env!("OUT_DIR")).join(format!("serve-{}.apk", std::process::id()));
        std::fs::write(&apk, b"PK\x03\x04 the APK").unwrap();
        let served = Arc::new(Served {
            apk: apk.clone(),
            path: "/0123456789abcdef/notes.apk".to_owned(),
            file_name: "notes.apk".to_owned(),
        });
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let address = listener.local_addr().unwrap();
        let server = {
            let served = Arc::clone(&served);
            thread::spawn(move || {
                listener
                    .incoming()
                    .take(5)
                    .map(|stream| served.answer(stream.unwrap()).unwrap())
                    .collect::<Vec<_>>()
            })
        };

        let response = get(
            address,
            "GET /0123456789abcdef/notes.apk HTTP/1.1\r\nHost: phone\r\nUser-Agent: Android\r\n\r\n",
        );
        let response = String::from_utf8(response).unwrap();
        assert!(response.starts_with("HTTP/1.1 200 OK\r\n"), "{response}");
        assert!(response.contains("\r\nContent-Type: application/vnd.android.package-archive\r\n"));
        assert!(response.contains("\r\nContent-Length: 12\r\n"));
        assert!(
            response.contains("\r\nContent-Disposition: attachment; filename=\"notes.apk\"\r\n")
        );
        assert!(response.ends_with("\r\n\r\nPK\x03\x04 the APK"));

        let response = get(address, "HEAD /0123456789abcdef/notes.apk HTTP/1.1\r\n\r\n");
        let response = String::from_utf8(response).unwrap();
        assert!(response.starts_with("HTTP/1.1 200 OK\r\n"));
        assert!(response.ends_with("\r\n\r\n"), "No body: {response}");

        for request in [
            "GET /notes.apk HTTP/1.1\r\n\r\n",
            "POST /0123456789abcdef/notes.apk HTTP/1.1\r\n\r\n",
        ] {
            let response = String::from_utf8(get(address, request)).unwrap();
            assert!(
                response.starts_with("HTTP/1.1 404 Not Found\r\n"),
                "{request}"
            );
        }
        // A connection opened ahead of time, and closed.
        assert_eq!(get(address, ""), b"");

        assert_eq!(server.join().unwrap(), [true, false, false, false, false]);
        std::fs::remove_file(apk).unwrap();
    }
}
