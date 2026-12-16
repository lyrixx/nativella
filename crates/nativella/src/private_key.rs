//! Private keys in PKCS #8 PEM files, as OpenSSL writes them, encrypted or
//! not: those that sign APKs (apk/signing.rs), and those of the certificates
//! that sign iOS apps (ios/certificate.rs).

use std::fs;
use std::io::{self, Write};
use std::path::Path;

use der::asn1::OctetString;
use der::{Decode, Encode};
use pkcs12::pbe_params::EncryptedPrivateKeyInfo;
use rsa::pkcs8::PrivateKeyInfo;
use x509_cert::spki::AlgorithmIdentifierOwned;

use crate::pem;

/// The variable that holds the password of an encrypted key, rather than an
/// argument, which the other users of the computer see.
pub const KEY_PASSWORD: &str = "NATIVELLA_KEY_PASSWORD";

const LABEL: &str = "PRIVATE KEY";
const ENCRYPTED_LABEL: &str = "ENCRYPTED PRIVATE KEY";
/// What PBKDF2 derives the key that encrypts a key in, as OWASP advises for
/// PBKDF2 with HMAC-SHA-256 (OpenSSL 3 does 2048).
const ITERATIONS: u32 = 600_000;

/// The PKCS #8 key, in DER, of the PEM file `path`: as `openssl genpkey`
/// writes it, or encrypted with `password`, as it does with `-aes256`.
pub fn read(path: &Path, password: Option<&str>) -> io::Result<Vec<u8>> {
    let text = fs::read_to_string(path).map_err(|error| {
        io::Error::new(
            error.kind(),
            format!("Cannot read the key {}: {error}.", path.display()),
        )
    })?;
    warn_if_readable_by_others(path);
    let in_path =
        |error: io::Error| io::Error::new(error.kind(), format!("{}: {error}", path.display()));

    if let Some(encrypted) = pem::decode(&text, ENCRYPTED_LABEL).map_err(in_path)? {
        let password = password.ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                format!(
                    "The key {} is encrypted: set {KEY_PASSWORD} to its password.",
                    path.display()
                ),
            )
        })?;
        return decrypt(&encrypted, password);
    }

    pem::decode(&text, LABEL).map_err(in_path)?.ok_or_else(|| {
        invalid(&format!(
            "{} is not a private key in PKCS #8 PEM, which starts with -----BEGIN PRIVATE KEY-----.",
            path.display()
        ))
    })
}

/// Writes the PKCS #8 key `key` to the new PEM file `path`, readable by its
/// owner only, encrypted with `password` if there is one. Fails if the file
/// exists, even when another process writes it meanwhile.
pub fn write(path: &Path, key: &[u8], password: Option<&str>) -> io::Result<()> {
    let text = match password {
        Some(password) => pem::encode(ENCRYPTED_LABEL, &encrypt(key, password)?),
        None => pem::encode(LABEL, key),
    };

    // Written aside, then linked in place: a run killed halfway leaves no
    // truncated key, and the link fails if the file exists.
    let mut staging = path.as_os_str().to_owned();
    staging.push(format!(".tmp-{}", std::process::id()));
    let staging = Path::new(&staging);
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(staging)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    drop(file);

    let linked = fs::hard_link(staging, path);
    fs::remove_file(staging)?;

    linked
}

/// The PKCS #8 key, in DER, of the encrypted key `encrypted`, in DER: PBES2,
/// as OpenSSL encrypts keys.
fn decrypt(encrypted: &[u8], password: &str) -> io::Result<Vec<u8>> {
    // The structure of RFC 5208, which PKCS #12 files hold too.
    let info = EncryptedPrivateKeyInfo::from_der(encrypted)
        .map_err(|_| invalid("The encrypted key is not an encrypted PKCS #8 key."))?;
    let algorithm = info
        .encryption_algorithm
        .to_der()
        .map_err(io::Error::other)?;
    let scheme = pkcs5::EncryptionScheme::try_from(algorithm.as_slice()).map_err(|_| {
        invalid("The key is encrypted in a way this command does not know: PBES2 only, as OpenSSL encrypts keys.")
    })?;

    scheme
        .decrypt(password.as_bytes(), info.encrypted_data.as_bytes())
        .ok()
        // A wrong password decrypts to garbage, whose padding fits once in
        // about 256 passwords: only a key tells the right one.
        .filter(|key| PrivateKeyInfo::from_der(key).is_ok())
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!("Cannot decrypt the key: is {KEY_PASSWORD} its password?"),
            )
        })
}

/// `key` encrypted with `password`, as OpenSSL does with `-aes256`: PBES2,
/// PBKDF2 with HMAC-SHA-256, AES-256-CBC. In DER.
fn encrypt(key: &[u8], password: &str) -> io::Result<Vec<u8>> {
    let mut salt = [0; 16];
    let mut iv = [0; 16];
    getrandom::fill(&mut salt).map_err(io::Error::other)?;
    getrandom::fill(&mut iv).map_err(io::Error::other)?;
    // pkcs5's errors are not std ones.
    let failed =
        |error: pkcs5::Error| io::Error::other(format!("Cannot encrypt the key: {error}."));
    let scheme = pkcs5::EncryptionScheme::from(
        pkcs5::pbes2::Parameters::pbkdf2_sha256_aes256cbc(ITERATIONS, &salt, &iv)
            .map_err(failed)?,
    );
    let encrypted = scheme.encrypt(password.as_bytes(), key).map_err(failed)?;

    EncryptedPrivateKeyInfo {
        encryption_algorithm: AlgorithmIdentifierOwned::from_der(
            &scheme.to_der().map_err(io::Error::other)?,
        )
        .map_err(io::Error::other)?,
        encrypted_data: OctetString::new(encrypted).map_err(io::Error::other)?,
    }
    .to_der()
    .map_err(io::Error::other)
}

/// Warns when the other users of the computer may read the key `path`.
fn warn_if_readable_by_others(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if fs::metadata(path).is_ok_and(|metadata| metadata.permissions().mode() & 0o044 != 0) {
            eprintln!(
                "Warning: the other users of this computer may read the key {}: make it readable by you only (chmod 600).",
                path.display()
            );
        }
    }
    #[cfg(not(unix))]
    let _ = path;
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A P-256 key, as `openssl pkcs8 -topk8 -v2 aes-256-cbc -v2prf
    /// hmacWithSHA256 -iter 1000` encrypts it with the password "nativella":
    /// few iterations, for the tests to run fast.
    const OPENSSL_KEY: &str = "-----BEGIN ENCRYPTED PRIVATE KEY-----
MIH0MF8GCSqGSIb3DQEFDTBSMDEGCSqGSIb3DQEFDDAkBBApa+iIrarLNq7D+dtX
ZwKqAgID6DAMBggqhkiG9w0CCQUAMB0GCWCGSAFlAwQBKgQQunOL/fmhIULH7Fu7
HohBugSBkIpRUsrEDMvQrM13r0l3uPnesckSlqeBQJjyWFfnHU7uar7ERSKjKzc4
ONIm/lo2l6jxzwxbuMCmzVPKdAYytjPgkQvQIMi+rZDMQRtyyzycufs1BKbHyKHq
UYDjlAA07yDM7Xxg9pzq0JWseFKS5XsMvD/LVvuVQAu7B/edChpapLfsD66pAzsa
PqZ+QJv8mQ==
-----END ENCRYPTED PRIVATE KEY-----
";

    fn dir(name: &str) -> std::path::PathBuf {
        let dir = Path::new(env!("OUT_DIR")).join(format!("{name}-{}", std::process::id()));
        // Left by a failed run of the same process id, as in a container.
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        dir
    }

    fn openssl_key(dir: &Path) -> std::path::PathBuf {
        let path = dir.join("openssl.pem");
        fs::write(&path, OPENSSL_KEY).unwrap();

        path
    }

    #[test]
    fn a_key_in_clear() {
        let dir = dir("private-key-clear");
        let path = dir.join("key.pem");

        write(&path, b"a key", None).unwrap();

        assert!(
            fs::read_to_string(&path)
                .unwrap()
                .starts_with("-----BEGIN PRIVATE KEY-----")
        );
        assert_eq!(read(&path, Some("ignored")).unwrap(), b"a key");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        let error = write(&path, b"another key", None).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(read(&path, None).unwrap(), b"a key");
        assert_eq!(
            fs::read_dir(&dir).unwrap().count(),
            1,
            "Nothing left aside."
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn an_encrypted_key() {
        let dir = dir("private-key-encrypted");
        let path = dir.join("key.pem");
        let key = read(&openssl_key(&dir), Some("nativella")).unwrap();

        write(&path, &key, Some("nativella")).unwrap();

        assert!(
            fs::read_to_string(&path)
                .unwrap()
                .starts_with("-----BEGIN ENCRYPTED PRIVATE KEY-----")
        );
        assert_eq!(read(&path, Some("nativella")).unwrap(), key);
        let error = read(&path, Some("wrong")).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
        let error = read(&path, None).unwrap_err();
        assert!(error.to_string().contains(KEY_PASSWORD), "{error}");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_wrong_password_is_refused_when_the_padding_fits() {
        let dir = dir("private-key-padding");

        // "wrong372" decrypts the key to bytes that end with a 1: a right
        // padding, as one wrong password in about 256 gives.
        let error = read(&openssl_key(&dir), Some("wrong372")).unwrap_err();

        assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn not_a_key() {
        let dir = dir("private-key-not");
        let path = dir.join("key.pem");
        fs::write(&path, pem::encode("RSA PRIVATE KEY", b"PKCS #1")).unwrap();

        let error = read(&path, None).unwrap_err();

        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert!(error.to_string().contains("PKCS #8"), "{error}");
        fs::remove_dir_all(dir).unwrap();
    }
}
