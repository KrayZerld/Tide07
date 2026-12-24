use std::fmt;
use std::io;
use std::time::Duration;

use hmac::{Hmac, Mac};
use rand::RngCore;
use sha2::Sha256;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

pub const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(5);
pub const TOKEN_LEN: usize = 32;
const NONCE_LEN: usize = 16;
const PROOF_LEN: usize = 32;
const LABEL: &[u8] = b"concord-ipc/1";

type HmacSha256 = Hmac<Sha256>;
type Proof = [u8; PROOF_LEN];

/// 128-bit session secret encoded as 32 lowercase ASCII hex digits.
///
/// Concord's IPC auth keys HMAC-SHA256 with the raw 32 ASCII bytes (never
/// hex-decoded) and never prints the secret in `Debug` or `Display`.
#[derive(Clone)]
pub struct SessionToken(Box<[u8]>);

impl SessionToken {
    /// Generates a cryptographically random 32-char lowercase hex token.
    pub fn generate() -> Self {
        let mut raw = [0u8; 16];
        rand::rngs::OsRng.fill_bytes(&mut raw);
        let mut hex = String::with_capacity(TOKEN_LEN);
        for byte in raw {
            use std::fmt::Write as _;
            let _ = write!(&mut hex, "{byte:02x}");
        }
        Self(hex.into_bytes().into_boxed_slice())
    }

    /// Parses and validates a 32-char lowercase hex token.
    pub fn parse(text: &str) -> Result<Self, AuthError> {
        let valid = text.len() == TOKEN_LEN
            && text
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
        if !valid {
            return Err(AuthError::BadToken);
        }
        Ok(Self(text.as_bytes().into()))
    }

    /// Returns the 32-char lowercase hex string for writing to Concord's stdin.
    pub fn as_str(&self) -> &str {
        // Validated to contain only ASCII hex digits.
        std::str::from_utf8(&self.0).unwrap_or("")
    }

    fn mac(&self) -> HmacSha256 {
        HmacSha256::new_from_slice(&self.0).expect("HMAC-SHA256 accepts any key length")
    }
}

impl fmt::Debug for SessionToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SessionToken(..)")
    }
}

#[derive(Debug, thiserror::Error)]
pub enum AuthError {
    #[error("session token must be 32 lowercase hex digits")]
    BadToken,
    #[error("IPC handshake timed out")]
    Timeout,
    #[error("IPC handshake I/O error: {0}")]
    Io(#[from] io::Error),
    #[error("peer sent malformed handshake frame")]
    Malformed,
    #[error("peer failed HMAC proof verification")]
    Rejected,
}

#[derive(Clone, Copy)]
enum Role {
    Initiator,
    Responder,
}

impl Role {
    fn byte(self) -> u8 {
        match self {
            Role::Initiator => 1,
            Role::Responder => 2,
        }
    }
}

fn keyed(token: &SessionToken, role: Role, initiator: &[u8], responder: &[u8]) -> HmacSha256 {
    let mut mac = token.mac();
    mac.update(LABEL);
    mac.update(&[role.byte()]);
    mac.update(initiator);
    mac.update(responder);
    mac
}

fn proof(token: &SessionToken, role: Role, initiator: &[u8], responder: &[u8]) -> Proof {
    keyed(token, role, initiator, responder)
        .finalize()
        .into_bytes()
        .into()
}

fn verify(
    token: &SessionToken,
    role: Role,
    initiator: &[u8],
    responder: &[u8],
    claimed: &[u8],
) -> Result<(), AuthError> {
    keyed(token, role, initiator, responder)
        .verify_slice(claimed)
        .map_err(|_| AuthError::Rejected)
}

fn random_nonce() -> [u8; NONCE_LEN] {
    let mut bytes = [0u8; NONCE_LEN];
    rand::rngs::OsRng.fill_bytes(&mut bytes);
    bytes
}

async fn send_framed<W: AsyncWrite + Unpin>(io: &mut W, body: &[u8]) -> Result<(), AuthError> {
    let len = u32::try_from(body.len()).map_err(|_| AuthError::Malformed)?;
    let mut buf = Vec::with_capacity(4 + body.len());
    buf.extend_from_slice(&len.to_le_bytes());
    buf.extend_from_slice(body);
    io.write_all(&buf).await?;
    io.flush().await?;
    Ok(())
}

async fn recv_exact_framed<R: AsyncRead + Unpin>(
    io: &mut R,
    expected_len: usize,
) -> Result<Vec<u8>, AuthError> {
    let mut header = [0u8; 4];
    io.read_exact(&mut header).await?;
    if u32::from_le_bytes(header) as usize != expected_len {
        return Err(AuthError::Malformed);
    }
    let mut body = vec![0u8; expected_len];
    io.read_exact(&mut body).await?;
    Ok(body)
}

/// Host-side responder handshake matching Concord's `concord_ipc::respond`.
///
/// The listening host verifies the dialing core (`Initiator`) within 5 seconds
/// before any JSON-RPC traffic flows on the connection.
pub async fn respond_handshake<IO>(io: &mut IO, token: &SessionToken) -> Result<(), AuthError>
where
    IO: AsyncRead + AsyncWrite + Unpin,
{
    tokio::time::timeout(HANDSHAKE_TIMEOUT, async {
        let initiator_nonce = recv_exact_framed(io, NONCE_LEN).await?;
        let responder_nonce = random_nonce();
        let mut reply = Vec::with_capacity(NONCE_LEN + PROOF_LEN);
        reply.extend_from_slice(&responder_nonce);
        reply.extend_from_slice(&proof(
            token,
            Role::Responder,
            &initiator_nonce,
            &responder_nonce,
        ));
        send_framed(io, &reply).await?;

        let claimed = recv_exact_framed(io, PROOF_LEN).await?;
        verify(
            token,
            Role::Initiator,
            &initiator_nonce,
            &responder_nonce,
            &claimed,
        )
    })
    .await
    .map_err(|_| AuthError::Timeout)?
}

/// Core-side initiator handshake (used in tests to emulate `concord.exe`).
#[cfg(test)]
pub async fn initiate_handshake<IO>(io: &mut IO, token: &SessionToken) -> Result<(), AuthError>
where
    IO: AsyncRead + AsyncWrite + Unpin,
{
    tokio::time::timeout(HANDSHAKE_TIMEOUT, async {
        let initiator_nonce = random_nonce();
        send_framed(io, &initiator_nonce).await?;

        let reply = recv_exact_framed(io, NONCE_LEN + PROOF_LEN).await?;
        let (responder_nonce, claimed) = reply.split_at(NONCE_LEN);
        verify(
            token,
            Role::Responder,
            &initiator_nonce,
            responder_nonce,
            claimed,
        )?;
        let our_proof = proof(token, Role::Initiator, &initiator_nonce, responder_nonce);
        send_framed(io, &our_proof).await
    })
    .await
    .map_err(|_| AuthError::Timeout)?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_validation_and_debug_redaction() {
        let generated = SessionToken::generate();
        assert_eq!(generated.as_str().len(), TOKEN_LEN);
        assert_eq!(format!("{generated:?}"), "SessionToken(..)");
        assert!(SessionToken::parse(generated.as_str()).is_ok());
        assert!(SessionToken::parse("ABCDEF0123456789abcdef0123456789").is_err());
        assert!(SessionToken::parse("short").is_err());
    }

    #[tokio::test]
    async fn mutual_handshake_succeeds_with_matching_token() {
        let token = SessionToken::generate();
        let (mut host_io, mut core_io) = tokio::io::duplex(256);

        let host_token = token.clone();
        let host_task =
            tokio::spawn(async move { respond_handshake(&mut host_io, &host_token).await });
        let core_task = tokio::spawn(async move { initiate_handshake(&mut core_io, &token).await });

        host_task.await.unwrap().expect("host handshake");
        core_task.await.unwrap().expect("core handshake");
    }

    #[tokio::test]
    async fn mutual_handshake_rejects_mismatched_token() {
        let host_token = SessionToken::generate();
        let wrong_token = SessionToken::generate();
        let (mut host_io, mut core_io) = tokio::io::duplex(256);

        let host_task =
            tokio::spawn(async move { respond_handshake(&mut host_io, &host_token).await });
        let core_task =
            tokio::spawn(async move { initiate_handshake(&mut core_io, &wrong_token).await });

        let core_res = core_task.await.unwrap();
        assert!(matches!(core_res, Err(AuthError::Rejected)));
        assert!(host_task.await.unwrap().is_err());
    }
}
