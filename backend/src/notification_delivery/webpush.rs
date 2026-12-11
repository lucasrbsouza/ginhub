//! Web Push: message encryption (RFC 8291, aes128gcm) and VAPID
//! authentication (RFC 8292), implemented with RustCrypto primitives.

use std::path::Path;

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes128Gcm, Nonce};
use anyhow::{Context, bail};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use hkdf::Hkdf;
use p256::ecdsa::signature::Signer;
use p256::ecdsa::{Signature, SigningKey};
use p256::elliptic_curve::Generate;
use p256::elliptic_curve::sec1::ToSec1Point;
use p256::pkcs8::{DecodePrivateKey, EncodePrivateKey, LineEnding};
use p256::{PublicKey, SecretKey};
use sha2::Sha256;

/// Record size advertised in the aes128gcm header.
const RECORD_SIZE: u32 = 4096;
/// Payloads must fit a single record (4096 - 16 tag - 1 delimiter - header).
pub const MAX_PAYLOAD: usize = 3800;

/// Application server (VAPID) key pair, persisted as PKCS#8 PEM with 0600.
pub struct VapidKeys {
    secret: SecretKey,
    public_b64: String,
}

impl VapidKeys {
    pub fn load_or_create(path: &Path) -> anyhow::Result<Self> {
        let secret = if path.is_file() {
            let pem = std::fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))?;
            SecretKey::from_pkcs8_pem(&pem).context("invalid VAPID private key")?
        } else {
            let secret = SecretKey::try_generate().context("system random number generator failed")?;
            let pem = secret.to_pkcs8_pem(LineEnding::LF).context("cannot encode VAPID key")?;
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            write_private(path, pem.as_bytes())?;
            tracing::info!(path = %path.display(), "generated new VAPID key pair");
            secret
        };
        let public_b64 = B64.encode(secret.public_key().to_sec1_point(false).as_bytes());
        Ok(VapidKeys { secret, public_b64 })
    }

    /// Uncompressed P-256 public key, base64url (the `applicationServerKey`).
    pub fn public_key(&self) -> &str {
        &self.public_b64
    }

    /// `Authorization` header value for a push endpoint.
    pub fn authorization(&self, endpoint: &str, subject: &str, now_unix: i64) -> anyhow::Result<String> {
        let url = url::Url::parse(endpoint).context("invalid push endpoint")?;
        let audience =
            format!("{}://{}", url.scheme(), url.host_str().unwrap_or_default()) + &url.port().map(|p| format!(":{p}")).unwrap_or_default();
        let header = B64.encode(br#"{"typ":"JWT","alg":"ES256"}"#);
        let claims = serde_json::json!({ "aud": audience, "exp": now_unix + 12 * 3600, "sub": subject });
        let claims = B64.encode(serde_json::to_vec(&claims)?);
        let signing_input = format!("{header}.{claims}");
        let key = SigningKey::from(&self.secret);
        let sig: Signature = key.sign(signing_input.as_bytes());
        let jwt = format!("{signing_input}.{}", B64.encode(sig.to_bytes()));
        Ok(format!("vapid t={jwt}, k={}", self.public_b64))
    }
}

#[cfg(unix)]
fn write_private(path: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let mut f = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(path)?;
    f.write_all(bytes)?;
    Ok(())
}

#[cfg(not(unix))]
fn write_private(path: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    std::fs::write(path, bytes)?;
    Ok(())
}

/// Encrypts `payload` for a subscription (`p256dh` and `auth` are base64url).
pub fn encrypt(payload: &[u8], p256dh_b64: &str, auth_b64: &str) -> anyhow::Result<Vec<u8>> {
    let ua_public = B64.decode(p256dh_b64.trim_end_matches('=')).context("invalid p256dh key")?;
    let auth = B64.decode(auth_b64.trim_end_matches('=')).context("invalid auth secret")?;
    let mut salt = [0u8; 16];
    getrandom::fill(&mut salt).context("system random number generator failed")?;
    let as_secret = SecretKey::try_generate().context("system random number generator failed")?;
    encrypt_with(payload, &ua_public, &auth, &as_secret, salt)
}

/// Deterministic core of [`encrypt`] (used by the RFC 8291 test vector).
pub fn encrypt_with(payload: &[u8], ua_public: &[u8], auth: &[u8], as_secret: &SecretKey, salt: [u8; 16]) -> anyhow::Result<Vec<u8>> {
    if payload.len() > MAX_PAYLOAD {
        bail!("push payload too large ({} bytes)", payload.len());
    }
    if auth.len() != 16 {
        bail!("auth secret must be 16 bytes");
    }
    let ua_key = PublicKey::from_sec1_bytes(ua_public).context("invalid subscriber public key")?;
    let as_public = as_secret.public_key().to_sec1_point(false);
    let shared = p256::ecdh::diffie_hellman(as_secret.to_nonzero_scalar(), ua_key.as_affine());

    // IKM = HKDF(auth, ecdh_secret, "WebPush: info" || 0x00 || ua_public || as_public)
    let mut key_info = Vec::with_capacity(14 + 65 + 65);
    key_info.extend_from_slice(b"WebPush: info\0");
    key_info.extend_from_slice(ua_public);
    key_info.extend_from_slice(as_public.as_bytes());
    let mut ikm = [0u8; 32];
    Hkdf::<Sha256>::new(Some(auth), shared.raw_secret_bytes())
        .expand(&key_info, &mut ikm)
        .map_err(|_| anyhow::anyhow!("hkdf expand failed"))?;

    let hk = Hkdf::<Sha256>::new(Some(&salt), &ikm);
    let mut cek = [0u8; 16];
    let mut nonce = [0u8; 12];
    hk.expand(b"Content-Encoding: aes128gcm\0", &mut cek).map_err(|_| anyhow::anyhow!("hkdf expand failed"))?;
    hk.expand(b"Content-Encoding: nonce\0", &mut nonce).map_err(|_| anyhow::anyhow!("hkdf expand failed"))?;

    let mut plaintext = Vec::with_capacity(payload.len() + 1);
    plaintext.extend_from_slice(payload);
    plaintext.push(0x02); // last-record padding delimiter
    let cipher = Aes128Gcm::new_from_slice(&cek).map_err(|_| anyhow::anyhow!("invalid key"))?;
    let ciphertext = cipher.encrypt(&Nonce::from(nonce), plaintext.as_ref()).map_err(|_| anyhow::anyhow!("encryption failed"))?;

    let mut body = Vec::with_capacity(16 + 4 + 1 + 65 + ciphertext.len());
    body.extend_from_slice(&salt);
    body.extend_from_slice(&RECORD_SIZE.to_be_bytes());
    body.push(as_public.as_bytes().len() as u8);
    body.extend_from_slice(as_public.as_bytes());
    body.extend_from_slice(&ciphertext);
    Ok(body)
}

/// Known push service hosts. Other hosts require GINHUB_PUSH_ALLOW_ANY_HOST=1.
const PUSH_HOSTS: &[&str] = &[
    "fcm.googleapis.com",
    "android.googleapis.com",
    // Chromium builds (and some Chrome channels) receive endpoints here.
    "jmt17.google.com",
    "updates.push.services.mozilla.com",
    "push.services.mozilla.com",
    "web.push.apple.com",
    "notify.windows.com",
    "push.apple.com",
];

/// Validates a subscription endpoint to avoid turning GinHub into an
/// arbitrary HTTP client (SSRF).
pub fn validate_endpoint(endpoint: &str, allow_any_host: bool, allow_insecure: bool) -> anyhow::Result<()> {
    let url = url::Url::parse(endpoint).context("invalid endpoint URL")?;
    if allow_insecure && matches!(url.scheme(), "http" | "https") {
        return Ok(());
    }
    if url.scheme() != "https" {
        bail!("push endpoints must use https");
    }
    let host = url.host_str().unwrap_or_default().to_lowercase();
    if host.is_empty() || host == "localhost" || host.parse::<std::net::IpAddr>().is_ok() || host.starts_with('[') {
        bail!("push endpoint host is not allowed");
    }
    if !allow_any_host && !PUSH_HOSTS.iter().any(|h| host == *h || host.ends_with(&format!(".{h}"))) {
        bail!("unknown push service host {host} (set GINHUB_PUSH_ALLOW_ANY_HOST=1 to allow it)");
    }
    Ok(())
}

#[derive(Debug)]
pub enum SendOutcome {
    Sent,
    /// Subscription expired or unsubscribed (404/410): remove it.
    Gone,
    /// Temporary failure: retry later.
    Retry(String),
    /// Permanent failure for this message.
    Failed(String),
}

pub struct PushMessage<'a> {
    pub endpoint: &'a str,
    pub p256dh: &'a str,
    pub auth: &'a str,
    pub payload: &'a [u8],
    pub ttl_secs: u32,
    pub urgency: &'a str,
    pub topic: Option<String>,
}

pub async fn send(client: &reqwest::Client, keys: &VapidKeys, subject: &str, msg: PushMessage<'_>) -> SendOutcome {
    let body = match encrypt(msg.payload, msg.p256dh, msg.auth) {
        Ok(b) => b,
        Err(e) => return SendOutcome::Failed(format!("encryption: {e}")),
    };
    let auth = match keys.authorization(msg.endpoint, subject, chrono::Utc::now().timestamp()) {
        Ok(a) => a,
        Err(e) => return SendOutcome::Failed(format!("vapid: {e}")),
    };
    let mut req = client
        .post(msg.endpoint)
        .header("Authorization", auth)
        .header("Content-Encoding", "aes128gcm")
        .header("Content-Type", "application/octet-stream")
        .header("TTL", msg.ttl_secs.to_string())
        .header("Urgency", msg.urgency)
        .body(body);
    if let Some(topic) = msg.topic {
        req = req.header("Topic", topic);
    }
    match req.send().await {
        Ok(resp) => {
            let status = resp.status().as_u16();
            match status {
                200..=299 => SendOutcome::Sent,
                404 | 410 => SendOutcome::Gone,
                429 | 500..=599 => SendOutcome::Retry(format!("push service returned HTTP {status}")),
                _ => {
                    let text = resp.text().await.unwrap_or_default();
                    SendOutcome::Failed(format!("push service returned HTTP {status}: {}", crate::sources::registry::truncate(&text, 200)))
                }
            }
        }
        Err(e) => SendOutcome::Retry(format!("network error: {e}")),
    }
}

/// `Topic` header: at most 32 base64url characters derived from a dedup key.
pub fn topic_for(key: &str) -> String {
    use sha2::Digest;
    let digest = Sha256::digest(key.as_bytes());
    B64.encode(digest)[..32].to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> Vec<u8> {
        B64.decode(s.replace([' ', '\n'], "")).unwrap()
    }

    /// RFC 8291, Section 5 / Appendix A.
    #[test]
    fn matches_rfc8291_test_vector() {
        let plaintext = b"When I grow up, I want to be a watermelon";
        let as_private = d("yfWPiYE-n46HLnH0KqZOF1fJJU3MYrct3AELtAQ-oRw");
        let ua_public = d("BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4");
        let auth = d("BTBZMqHH6r4Tts7J_aSIgg");
        let salt: [u8; 16] = d("DGv6ra1nlYgDCS1FRnbzlw").try_into().unwrap();
        let secret = SecretKey::from_slice(&as_private).unwrap();
        let body = encrypt_with(plaintext, &ua_public, &auth, &secret, salt).unwrap();
        let expected = d("DGv6ra1nlYgDCS1FRnbzlwAAEABBBP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27ml\
             mlMoZIIgDll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A_yl95bQpu6cVPT\
             pK4Mqgkf1CXztLVBSt2Ks3oZwbuwXPXLWyouBWLVWGNWQexSgSxsj_Qulcy4a-fN");
        assert_eq!(body, expected);
    }

    #[test]
    fn vapid_keys_persist_and_sign() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("vapid.pem");
        let k1 = VapidKeys::load_or_create(&path).unwrap();
        let k2 = VapidKeys::load_or_create(&path).unwrap();
        assert_eq!(k1.public_key(), k2.public_key());
        assert_eq!(B64.decode(k1.public_key()).unwrap().len(), 65);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        }
        let header = k1.authorization("https://fcm.googleapis.com/fcm/send/abc", "mailto:a@b.c", 1_700_000_000).unwrap();
        assert!(header.starts_with("vapid t="));
        let jwt = header.trim_start_matches("vapid t=").split(',').next().unwrap();
        let parts: Vec<_> = jwt.split('.').collect();
        assert_eq!(parts.len(), 3);
        let claims: serde_json::Value = serde_json::from_slice(&B64.decode(parts[1]).unwrap()).unwrap();
        assert_eq!(claims["aud"], "https://fcm.googleapis.com");
        // Verify the ES256 signature with the public key.
        use p256::ecdsa::signature::Verifier;
        let vk = p256::ecdsa::VerifyingKey::from_sec1_bytes(&B64.decode(k1.public_key()).unwrap()).unwrap();
        let sig = Signature::from_slice(&B64.decode(parts[2]).unwrap()).unwrap();
        vk.verify(format!("{}.{}", parts[0], parts[1]).as_bytes(), &sig).unwrap();
    }

    #[test]
    fn endpoint_validation() {
        assert!(validate_endpoint("https://fcm.googleapis.com/fcm/send/x", false, false).is_ok());
        assert!(validate_endpoint("https://updates.push.services.mozilla.com/wpush/v2/x", false, false).is_ok());
        assert!(validate_endpoint("https://jmt17.google.com/fcm/send/x", false, false).is_ok());
        assert!(validate_endpoint("https://wns2-par02p.notify.windows.com/w/?token=x", false, false).is_ok());
        assert!(validate_endpoint("https://evil.example.com/x", false, false).is_err());
        assert!(validate_endpoint("http://fcm.googleapis.com/x", false, false).is_err());
        assert!(validate_endpoint("https://127.0.0.1/x", true, false).is_err());
        assert!(validate_endpoint("https://localhost/x", true, false).is_err());
        assert!(validate_endpoint("https://evil.example.com/x", false, false).is_err());
        assert!(validate_endpoint("https://evil.example.com/x", true, false).is_ok());
        assert!(validate_endpoint("http://127.0.0.1:9/x", false, true).is_ok());
    }

    #[test]
    fn topics_are_short() {
        assert_eq!(topic_for("anything").len(), 32);
    }
}
