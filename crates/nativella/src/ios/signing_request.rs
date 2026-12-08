//! `nativella ios-csr`: a private key, and the certificate signing request
//! (CSR) that the Apple Developer website issues a certificate for, as
//! Keychain Access makes them, without a Mac or OpenSSL: an RSA key of 2048
//! bits, and a PKCS #10 request for a name and an email address, signed with
//! the key (SHA-256 with RSA).

use std::fs::File;
use std::io::{self, Write};
use std::path::Path;

use der::asn1::{BitString, Ia5StringRef, SetOfVec, Utf8StringRef};
use der::oid::ObjectIdentifier;
use der::{Any, Decode, Encode};
use rsa::RsaPrivateKey;
use rsa::pkcs1v15::{Signature, SigningKey};
use rsa::pkcs8::{EncodePrivateKey, EncodePublicKey};
use rsa::rand_core::OsRng;
use rsa::sha2::Sha256;
use rsa::signature::{SignatureEncoding, Signer};
use x509_cert::attr::AttributeTypeAndValue;
use x509_cert::name::{Name, RdnSequence, RelativeDistinguishedName};
use x509_cert::request::{CertReq, CertReqInfo, Version};
use x509_cert::spki::{DynSignatureAlgorithmIdentifier, SubjectPublicKeyInfoOwned};

use crate::{pem, private_key};

/// The size of the keys of Apple's certificates of developers.
const KEY_BITS: usize = 2048;
const ID_COMMON_NAME: ObjectIdentifier = ObjectIdentifier::new_unwrap("2.5.4.3");
const ID_EMAIL_ADDRESS: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.9.1");

/// Writes a new private key to `key`, encrypted with `password` if there is
/// one, and its request to `request`, for `name` and `email`. Fails, writing
/// nothing, if either file exists.
pub fn write(
    key: &Path,
    request: &Path,
    name: &str,
    email: &str,
    password: Option<&str>,
) -> io::Result<()> {
    let subject = subject(name, email)?;
    for path in [key, request] {
        if path.exists() {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                format!(
                    "{} exists: move it away first, as it may go with a certificate.",
                    path.display()
                ),
            ));
        }
    }

    let private_key = RsaPrivateKey::new(&mut OsRng, KEY_BITS).map_err(io::Error::other)?;
    let der = signing_request(&private_key, subject)?;
    private_key::write(
        key,
        private_key
            .to_pkcs8_der()
            .map_err(io::Error::other)?
            .as_bytes(),
        password,
    )?;
    File::create_new(request)?.write_all(pem::encode("CERTIFICATE REQUEST", &der).as_bytes())
}

/// The name of the request: the common name and the email address, as
/// Keychain Access asks for them.
fn subject(name: &str, email: &str) -> io::Result<Name> {
    let invalid = |message: String| io::Error::new(io::ErrorKind::InvalidInput, message);
    if name.trim().is_empty() {
        return Err(invalid("The name is empty.".to_owned()));
    }
    if !email.is_ascii() || !email.contains('@') {
        return Err(invalid(format!("\"{email}\" is not an email address.")));
    }

    let attribute = |oid, value: der::Result<Any>| -> io::Result<RelativeDistinguishedName> {
        let value = value.map_err(io::Error::other)?;

        Ok(RelativeDistinguishedName(
            SetOfVec::try_from(vec![AttributeTypeAndValue { oid, value }])
                .map_err(io::Error::other)?,
        ))
    };
    let common_name = attribute(
        ID_COMMON_NAME,
        Utf8StringRef::new(name).and_then(|name| Any::encode_from(&name)),
    )?;
    let email_address = attribute(
        ID_EMAIL_ADDRESS,
        Ia5StringRef::new(email).and_then(|email| Any::encode_from(&email)),
    )?;

    Ok(RdnSequence(vec![common_name, email_address]))
}

/// The request of `key` for `subject`, in DER, without attributes, as
/// Keychain Access makes it. Not with x509-cert's builder, which adds an empty
/// list of requested extensions, which RFC 5280 does not allow.
fn signing_request(key: &RsaPrivateKey, subject: Name) -> io::Result<Vec<u8>> {
    let public_key = key
        .to_public_key()
        .to_public_key_der()
        .map_err(io::Error::other)?;
    let info = CertReqInfo {
        version: Version::V1,
        subject,
        public_key: SubjectPublicKeyInfoOwned::from_der(public_key.as_bytes())
            .map_err(io::Error::other)?,
        attributes: SetOfVec::new(),
    };
    let signer = SigningKey::<Sha256>::new(key.clone());
    let signature: Signature = signer.sign(&info.to_der().map_err(io::Error::other)?);

    CertReq {
        info,
        algorithm: signer
            .signature_algorithm_identifier()
            .map_err(io::Error::other)?,
        signature: BitString::from_bytes(&signature.to_bytes()).map_err(io::Error::other)?,
    }
    .to_der()
    .map_err(io::Error::other)
}

#[cfg(test)]
mod tests {
    use rsa::pkcs1v15::VerifyingKey;
    use rsa::pkcs8::DecodePrivateKey;
    use rsa::signature::Verifier;

    use super::*;
    use crate::ios::certificate::tests::{PASSWORD, testdata};

    #[test]
    fn a_request_signed_by_its_key() {
        let key = RsaPrivateKey::from_pkcs8_der(
            &private_key::read(&testdata("developer-key.pem"), Some(PASSWORD)).unwrap(),
        )
        .unwrap();

        let der = signing_request(&key, subject("Jane Doe", "jane@example.com").unwrap()).unwrap();

        let request = CertReq::from_der(&der).unwrap();
        // As RFC 4514 writes names: the last attribute first.
        assert_eq!(
            request.info.subject.to_string(),
            "EMAIL=jane@example.com,CN=Jane Doe"
        );
        assert_eq!(
            request.info.public_key.to_der().unwrap(),
            key.to_public_key().to_public_key_der().unwrap().as_bytes()
        );
        assert_eq!(
            request.algorithm.oid,
            ObjectIdentifier::new_unwrap("1.2.840.113549.1.1.11"),
            "SHA-256 with RSA."
        );
        assert!(request.info.attributes.is_empty());
        VerifyingKey::<Sha256>::new(key.to_public_key())
            .verify(
                &request.info.to_der().unwrap(),
                &Signature::try_from(request.signature.raw_bytes()).unwrap(),
            )
            .unwrap();
    }

    #[test]
    fn a_wrong_subject() {
        assert!(subject(" ", "jane@example.com").is_err());
        assert!(subject("Jane Doe", "jane").is_err());
        assert!(subject("Jane Doe", "jané@example.com").is_err());
        assert!(subject("Jöhn Dœ", "john@example.com").is_ok());
    }

    #[test]
    fn existing_files_stay() {
        let dir = Path::new(env!("OUT_DIR")).join(format!("csr-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let key = dir.join("ios-key.pem");
        std::fs::write(&key, "a key").unwrap();

        let error = write(
            &key,
            &dir.join("ios.csr"),
            "Jane Doe",
            "jane@example.com",
            None,
        )
        .unwrap_err();

        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read_to_string(&key).unwrap(), "a key");
        assert!(!dir.join("ios.csr").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
