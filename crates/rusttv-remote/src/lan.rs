//! HTTPS with a certificate from the home network's own certificate
//! authority (PROFILES.md § 8), as other devices there get theirs: the TV
//! makes a key and a certificate signing request (CSR) for `<name>.lan`;
//! the person has it signed (`lan-ca.sh sign` on the authority's machine)
//! and gives the certificate back. Phones and computers that trust that
//! authority then open `https://<name>.lan:8485/` with no warning.
//!
//! Only the checks and the conversions are here; the launcher keeps the
//! files.

use std::sync::Arc;

use rcgen::{CertificateParams, DistinguishedName, DnType, KeyPair, SanType};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use rustls::sign::CertifiedKey;

use crate::RemoteError;

/// The largest certificate chain accepted, PEM or DER.
pub const MAX_CHAIN_BYTES: usize = 16 * 1024;

/// A new key and its signing request.
#[derive(Clone)]
pub struct Request {
    /// The private key (PKCS #8 DER), for the launcher's private storage.
    pub key_der: Vec<u8>,
    /// The request, PEM, to give to the certificate authority.
    pub csr_pem: String,
}

impl std::fmt::Debug for Request {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never log a private key.
        f.debug_struct("Request").finish_non_exhaustive()
    }
}

/// A new ECDSA P-256 key and a request for `host` (`<name>.lan`).
pub fn request(host: &str) -> Result<Request, RemoteError> {
    let key = KeyPair::generate().map_err(tls)?;
    let mut params = CertificateParams::default();
    params.distinguished_name = DistinguishedName::new();
    params.distinguished_name.push(DnType::CommonName, host);
    params.subject_alt_names = vec![SanType::DnsName(host.try_into().map_err(tls)?)];
    let csr = params.serialize_request(&key).map_err(tls)?;
    Ok(Request {
        key_der: key.serialize_der(),
        csr_pem: pem("CERTIFICATE REQUEST", csr.der()),
    })
}

/// An installed certificate, ready to serve.
#[derive(Clone)]
pub struct LanCertificate {
    /// The chain and its key, for rustls.
    pub key: Arc<CertifiedKey>,
    /// When it stops being valid, seconds since 1970.
    pub not_after: u64,
}

impl std::fmt::Debug for LanCertificate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LanCertificate")
            .field("not_after", &self.not_after)
            .finish_non_exhaustive()
    }
}

/// Why a certificate was refused (the page names it).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// Not a certificate (PEM or DER), or too big.
    NotACertificate,
    /// It is for another key: not the one of the last request.
    OtherKey,
    /// It has already expired.
    Expired,
}

/// Checks a certificate chain (PEM blocks, or one DER certificate) against
/// `key_der` (the key of the request) at `now` (seconds since 1970).
pub fn install(key_der: &[u8], chain: &[u8], now: u64) -> Result<LanCertificate, Refusal> {
    if chain.len() > MAX_CHAIN_BYTES {
        return Err(Refusal::NotACertificate);
    }
    let certificates = if chain.starts_with(b"-----BEGIN") {
        from_pem(chain).ok_or(Refusal::NotACertificate)?
    } else {
        vec![chain.to_vec()]
    };
    let not_after = certificates
        .first()
        .and_then(|leaf| not_after(leaf))
        .ok_or(Refusal::NotACertificate)?;
    if not_after <= now {
        return Err(Refusal::Expired);
    }
    let private = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key_der.to_vec()));
    let signing =
        rustls::crypto::ring::sign::any_supported_type(&private).map_err(|_| Refusal::OtherKey)?;
    let chain: Vec<CertificateDer<'static>> =
        certificates.into_iter().map(CertificateDer::from).collect();
    let key = CertifiedKey::new(chain, signing);
    key.keys_match().map_err(|_| Refusal::OtherKey)?;
    Ok(LanCertificate {
        key: Arc::new(key),
        not_after,
    })
}

/// The DER of every `CERTIFICATE` block of a PEM text.
fn from_pem(text: &[u8]) -> Option<Vec<Vec<u8>>> {
    let text = std::str::from_utf8(text).ok()?;
    let mut found = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find("-----BEGIN CERTIFICATE-----") {
        let body = &rest[start + "-----BEGIN CERTIFICATE-----".len()..];
        let end = body.find("-----END CERTIFICATE-----")?;
        found.push(unbase64(&body[..end])?);
        rest = &body[end..];
        if found.len() > 8 {
            return None;
        }
    }
    (!found.is_empty()).then_some(found)
}

/// PEM: base64 in lines of 64 between the `BEGIN` and `END` lines.
fn pem(label: &str, der: &[u8]) -> String {
    let encoded = crate::hex::base64(der);
    let mut text = format!("-----BEGIN {label}-----\n");
    for line in encoded.as_bytes().chunks(64) {
        text.push_str(&String::from_utf8_lossy(line));
        text.push('\n');
    }
    text.push_str(&format!("-----END {label}-----\n"));
    text
}

/// Decodes standard base64, skipping white space.
fn unbase64(text: &str) -> Option<Vec<u8>> {
    let value = |byte: u8| match byte {
        b'A'..=b'Z' => Some(byte - b'A'),
        b'a'..=b'z' => Some(byte - b'a' + 26),
        b'0'..=b'9' => Some(byte - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    };
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let mut bits = 0_u32;
    let mut count = 0;
    for byte in text.bytes() {
        if byte.is_ascii_whitespace() {
            continue;
        }
        if byte == b'=' {
            break;
        }
        bits = (bits << 6) | u32::from(value(byte)?);
        count += 6;
        if count >= 8 {
            count -= 8;
            out.push(u8::try_from((bits >> count) & 0xFF).ok()?);
        }
    }
    Some(out)
}

/// A DER element at `at`: its tag, and where its content starts and ends.
fn element(der: &[u8], at: usize) -> Option<(u8, usize, usize)> {
    let tag = *der.get(at)?;
    let first = *der.get(at + 1)?;
    let (length, start) = if first < 0x80 {
        (usize::from(first), at + 2)
    } else {
        let bytes = usize::from(first & 0x7F);
        if bytes == 0 || bytes > 3 {
            return None;
        }
        let length = der
            .get(at + 2..at + 2 + bytes)?
            .iter()
            .fold(0, |length, byte| (length << 8) | usize::from(*byte));
        (length, at + 2 + bytes)
    };
    let end = start.checked_add(length)?;
    (end <= der.len()).then_some((tag, start, end))
}

/// A certificate's `notAfter`, seconds since 1970 (RFC 5280 § 4.1).
fn not_after(der: &[u8]) -> Option<u64> {
    const SEQUENCE: u8 = 0x30;
    let (SEQUENCE, certificate, _) = element(der, 0)? else {
        return None;
    };
    let (SEQUENCE, mut at, _) = element(der, certificate)? else {
        return None;
    };
    // [0] version, if there.
    if der.get(at) == Some(&0xA0) {
        at = element(der, at)?.2;
    }
    // Serial number, signature algorithm, issuer.
    for _ in 0..3 {
        at = element(der, at)?.2;
    }
    let (SEQUENCE, validity, _) = element(der, at)? else {
        return None;
    };
    let not_before_end = element(der, validity)?.2;
    let (tag, start, end) = element(der, not_before_end)?;
    time(tag, der.get(start..end)?)
}

/// UTCTime (`YYMMDDHHMMSSZ`) or GeneralizedTime (`YYYYMMDDHHMMSSZ`) as
/// seconds since 1970.
fn time(tag: u8, text: &[u8]) -> Option<u64> {
    let text = std::str::from_utf8(text).ok()?.strip_suffix('Z')?;
    let (year, rest) = match tag {
        0x17 if text.len() == 12 => {
            let short: u64 = text.get(..2)?.parse().ok()?;
            (
                if short < 50 {
                    2000 + short
                } else {
                    1900 + short
                },
                &text[2..],
            )
        }
        0x18 if text.len() == 14 => (text.get(..4)?.parse().ok()?, &text[4..]),
        _ => return None,
    };
    let field = |at: usize| -> Option<u64> { rest.get(at..at + 2)?.parse().ok() };
    let (month, day) = (field(0)?, field(2)?);
    let (hour, minute, second) = (field(4)?, field(6)?, field(8)?);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    // Days from 1970-01-01 (days-from-civil, Howard Hinnant).
    let (y, m) = if month <= 2 {
        (year - 1, month + 9)
    } else {
        (year, month - 3)
    };
    let era = y / 400;
    let year_of_era = y - era * 400;
    let day_of_year = (153 * m + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    let days = (era * 146_097 + day_of_era).checked_sub(719_468)?;
    Some(days * 86_400 + hour * 3600 + minute * 60 + second)
}

fn tls(error: impl std::fmt::Display) -> RemoteError {
    RemoteError::Invalid(format!("tls: {error}"))
}

#[cfg(test)]
mod tests {
    use rcgen::{BasicConstraints, IsCa, Issuer};

    use super::*;

    /// 2026-12-07, in seconds since 1970.
    const NOW: u64 = 1_796_601_600;

    /// A home certificate authority, as `lan-ca.sh` makes one.
    fn authority() -> (CertificateParams, KeyPair) {
        let key = KeyPair::generate().unwrap();
        let mut params = CertificateParams::default();
        params.distinguished_name = DistinguishedName::new();
        params
            .distinguished_name
            .push(DnType::CommonName, "Home LAN CA");
        params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        (params, key)
    }

    /// Signs for the request's key like `lan-ca.sh sign`: a certificate for
    /// `rusttv.example.lan`, valid from 2026 to `until`.
    fn sign(request: &Request, until: i32) -> String {
        let (params, key) = authority();
        let issuer = Issuer::new(params, &key);
        let subject = KeyPair::try_from(request.key_der.as_slice()).unwrap();
        let mut leaf = CertificateParams::new(vec!["rusttv.example.lan".to_owned()]).unwrap();
        leaf.not_before = rcgen::date_time_ymd(2026, 1, 1);
        leaf.not_after = rcgen::date_time_ymd(until, 1, 1);
        let certificate = leaf.signed_by(&subject, &issuer).unwrap();
        pem("CERTIFICATE", certificate.der())
    }

    #[test]
    fn a_signed_request_installs_with_its_key_only() {
        let request = request("rusttv.example.lan").unwrap();
        assert!(
            request
                .csr_pem
                .starts_with("-----BEGIN CERTIFICATE REQUEST-----\n")
        );
        let pem = sign(&request, 2028);
        let installed = install(&request.key_der, pem.as_bytes(), NOW).unwrap();
        // 2028-01-01T00:00:00Z.
        assert_eq!(installed.not_after, 1_830_297_600);

        let other = super::request("rusttv.example.lan").unwrap();
        assert_eq!(
            install(&other.key_der, pem.as_bytes(), NOW).unwrap_err(),
            Refusal::OtherKey
        );
        assert_eq!(
            install(&request.key_der, sign(&request, 2026).as_bytes(), NOW).unwrap_err(),
            Refusal::Expired
        );
        assert_eq!(
            install(&request.key_der, b"-----BEGIN nonsense", NOW).unwrap_err(),
            Refusal::NotACertificate
        );
        assert_eq!(
            install(&request.key_der, &[0x30, 0x03, 1, 2, 3], NOW).unwrap_err(),
            Refusal::NotACertificate
        );
    }

    #[test]
    fn times_and_base64_round_trip() {
        assert_eq!(time(0x17, b"700101000000Z"), Some(0));
        assert_eq!(time(0x18, b"20280101000000Z"), Some(1_830_297_600));
        assert_eq!(time(0x17, b"281301000000Z"), None, "month 13");
        let bytes: Vec<u8> = (0..=255).collect();
        let text = pem("X", &bytes);
        let body: String = text.lines().filter(|l| !l.starts_with("-----")).collect();
        assert_eq!(unbase64(&body).unwrap(), bytes);
    }
}
