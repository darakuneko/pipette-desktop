// SPDX-License-Identifier: GPL-2.0-or-later
//! The minisign signature of an update, as scripts/update-manifest/sign.ts writes it: the
//! public key and the signature are the text of a minisign file, encoded in
//! base64 once more. The signature's trusted comment, which the signature
//! covers, names the version the file was signed for.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use minisign_verify::{PublicKey, Signature};
use semver::Version;

#[derive(Debug, thiserror::Error)]
pub enum SignatureError {
    #[error("the key or the signature is not in base64 form")]
    Encoding,
    #[error(transparent)]
    Invalid(#[from] minisign_verify::Error),
    #[error("the signature names no version")]
    NoVersion,
    #[error("signed for version {signed}, announced as {announced}")]
    OtherVersion { signed: String, announced: String },
}

fn text_of(encoded: &str) -> Result<String, SignatureError> {
    let bytes = STANDARD.decode(encoded).map_err(|_| SignatureError::Encoding)?;
    String::from_utf8(bytes).map_err(|_| SignatureError::Encoding)
}

/// Checks that `signature` signs `data` with the key `pubkey`, for the
/// version `announced`.
pub(crate) fn verify(
    data: &[u8],
    signature: &str,
    pubkey: &str,
    announced: &str,
) -> Result<(), SignatureError> {
    let key = PublicKey::decode(&text_of(pubkey)?)?;
    let signature = Signature::decode(&text_of(signature)?)?;
    // Signatures over the file itself, not over its hash, are taken too, as
    // the updater of 0.5.x and 0.6.x takes them.
    key.verify(data, &signature, true)?;
    // The trusted comment is read only now that the signature covers it.
    let signed = signature
        .trusted_comment()
        .split('\t')
        .find_map(|field| field.strip_prefix("version:"))
        .ok_or(SignatureError::NoVersion)?;
    let parse = |version: &str| Version::parse(version.trim_start_matches('v'));
    let same = match (parse(signed), parse(announced)) {
        (Ok(signed), Ok(announced)) => signed == announced,
        _ => signed == announced,
    };
    if same {
        Ok(())
    } else {
        Err(SignatureError::OtherVersion { signed: signed.to_owned(), announced: announced.to_owned() })
    }
}
