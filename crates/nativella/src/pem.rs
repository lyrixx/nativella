//! PEM, as OpenSSL writes it: DER in base64 between `-----BEGIN <label>-----`
//! and `-----END <label>-----`, in lines of 64 characters.

use std::io;

use base64::Engine;
use base64::prelude::BASE64_STANDARD;

/// `der` in PEM, under `label`.
pub fn encode(label: &str, der: &[u8]) -> String {
    let base64 = BASE64_STANDARD.encode(der);
    let mut pem = format!("-----BEGIN {label}-----\n");
    for line in base64.as_bytes().chunks(64) {
        pem.push_str(std::str::from_utf8(line).expect("base64 is ASCII."));
        pem.push('\n');
    }
    pem.push_str(&format!("-----END {label}-----\n"));

    pem
}

/// The DER of every block of `text` under `label`, in order: none when it
/// has none.
pub fn decode_all(text: &str, label: &str) -> io::Result<Vec<Vec<u8>>> {
    let begin = format!("-----BEGIN {label}-----");
    let end = format!("-----END {label}-----");
    let mut blocks = Vec::new();
    let mut rest = text;
    while let Some((_, after)) = rest.split_once(&begin) {
        let (contents, after) = after.split_once(&end).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("A {label} has no end, {end}."),
            )
        })?;
        let base64: String = contents.split_whitespace().collect();
        blocks.push(BASE64_STANDARD.decode(base64).map_err(|_| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("A {label} is not in base64."),
            )
        })?);
        rest = after;
    }

    Ok(blocks)
}

/// The DER of the first block of `text` under `label`, if it has one.
pub fn decode(text: &str, label: &str) -> io::Result<Option<Vec<u8>>> {
    Ok(decode_all(text, label)?.into_iter().next())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_round_trip() {
        let der: Vec<u8> = (0..=255).collect();

        let pem = encode("CERTIFICATE", &der);

        assert!(pem.starts_with("-----BEGIN CERTIFICATE-----\n"));
        assert!(pem.ends_with("\n-----END CERTIFICATE-----\n"));
        assert!(pem.lines().all(|line| line.len() <= 64));
        assert_eq!(decode(&pem, "CERTIFICATE").unwrap().unwrap(), der);
        assert_eq!(decode(&pem, "PRIVATE KEY").unwrap(), None);
    }

    #[test]
    fn several_blocks() {
        let text = format!(
            "Bag Attributes\n{}subject=…\n{}",
            encode("CERTIFICATE", b"first"),
            encode("CERTIFICATE", b"second")
        );

        assert_eq!(
            decode_all(&text, "CERTIFICATE").unwrap(),
            [b"first".to_vec(), b"second".to_vec()]
        );
    }

    #[test]
    fn a_label_is_whole() {
        let pem = encode("ENCRYPTED PRIVATE KEY", b"key");

        assert_eq!(decode(&pem, "PRIVATE KEY").unwrap(), None);
    }

    #[test]
    fn broken_blocks() {
        assert!(decode("-----BEGIN CERTIFICATE-----\nAAAA\n", "CERTIFICATE").is_err());
        assert!(
            decode(
                "-----BEGIN CERTIFICATE-----\n!!!\n-----END CERTIFICATE-----\n",
                "CERTIFICATE"
            )
            .is_err()
        );
    }
}
