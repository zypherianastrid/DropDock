use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use reqwest::header::{HeaderMap, WWW_AUTHENTICATE};

use crate::error::EngineError;

/// Supported HTTP authentication challenge schemes detected from `WWW-Authenticate`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthChallengeKind {
    Basic,
    Digest,
    Ntlm,
}

/// Inspects all `WWW-Authenticate` response headers and chooses the strongest supported scheme
/// (`Digest` > `NTLM` > `Basic`), returning its kind and raw header value.
pub fn parse_www_authenticate(headers: &HeaderMap) -> Option<(AuthChallengeKind, String)> {
    let mut best: Option<(AuthChallengeKind, String)> = None;
    for val in headers.get_all(WWW_AUTHENTICATE) {
        let Ok(raw) = val.to_str() else {
            continue;
        };
        let trimmed = raw.trim();
        let lower = trimmed.to_ascii_lowercase();
        if lower.starts_with("digest ") || lower == "digest" {
            return Some((AuthChallengeKind::Digest, trimmed.to_owned()));
        }
        if (lower.starts_with("ntlm ") || lower == "ntlm")
            && best.as_ref().is_none_or(|(k, _)| *k == AuthChallengeKind::Basic)
        {
            best = Some((AuthChallengeKind::Ntlm, trimmed.to_owned()));
        } else if (lower.starts_with("basic ") || lower == "basic") && best.is_none() {
            best = Some((AuthChallengeKind::Basic, trimmed.to_owned()));
        }
    }
    best
}

/// Splits `DOMAIN\username` into `(domain, username)`, leaving plain usernames with an empty domain.
pub fn split_domain_username(raw_username: &str) -> (String, String) {
    let trimmed = raw_username.trim();
    if let Some((domain, user)) = trimmed.split_once('\\') {
        (domain.trim().to_owned(), user.trim().to_owned())
    } else {
        (String::new(), trimmed.to_owned())
    }
}

/// Extracts the request target (`path` + optional `?query`) expected by Digest `uri=` fields.
pub fn request_uri_for_url(raw_url: &str) -> String {
    let Ok(parsed) = url::Url::parse(raw_url) else {
        return "/".to_owned();
    };
    let path = if parsed.path().is_empty() {
        "/"
    } else {
        parsed.path()
    };
    match parsed.query() {
        Some(q) if !q.is_empty() => format!("{path}?{q}"),
        _ => path.to_owned(),
    }
}

/// Computes an RFC 2617 / RFC 7616 `Authorization: Digest ...` header for a `401` challenge.
pub fn build_digest_authorization(
    www_authenticate: &str,
    username: &str,
    password: &str,
    uri: &str,
    custom_cnonce: Option<&str>,
) -> Result<String, EngineError> {
    let mut prompt = digest_auth::parse(www_authenticate)
        .map_err(|e| EngineError::Io(format!("invalid Digest WWW-Authenticate challenge: {e}")))?;
    let mut ctx = digest_auth::AuthContext::new(username, password, uri);
    if let Some(cnonce) = custom_cnonce {
        ctx.set_custom_cnonce(cnonce);
    }
    let answer = prompt
        .respond(&ctx)
        .map_err(|e| EngineError::Io(format!("failed computing Digest authorization: {e}")))?;
    Ok(answer.to_string())
}

/// Builds an NTLM Type 1 (Negotiate) `Authorization: NTLM ...` header value.
pub fn build_ntlm_type1_header(domain: &str, workstation: &str) -> Result<String, EngineError> {
    let mut flags = ntlmclient::Flags::NEGOTIATE_UNICODE
        | ntlmclient::Flags::REQUEST_TARGET
        | ntlmclient::Flags::NEGOTIATE_NTLM;
    if !workstation.trim().is_empty() {
        flags |= ntlmclient::Flags::NEGOTIATE_WORKSTATION_SUPPLIED;
    }
    let msg = ntlmclient::Message::Negotiate(ntlmclient::NegotiateMessage {
        flags,
        supplied_domain: domain.trim().to_owned(),
        supplied_workstation: workstation.trim().to_owned(),
        os_version: Default::default(),
    });
    let bytes = msg
        .to_bytes()
        .map_err(|e| EngineError::Io(format!("failed encoding NTLM negotiate message: {e}")))?;
    Ok(format!("NTLM {}", BASE64.encode(bytes)))
}

/// Parses an NTLM Type 2 `WWW-Authenticate: NTLM <base64>` challenge and produces a Type 3
/// NTLMv2 `Authorization: NTLM ...` response header.
pub fn build_ntlm_type3_header(
    www_authenticate: &str,
    raw_username: &str,
    password: &str,
    workstation: &str,
) -> Result<String, EngineError> {
    let challenge_b64 = www_authenticate
        .split_whitespace()
        .nth(1)
        .ok_or_else(|| EngineError::Io("NTLM challenge header missing base64 token".to_owned()))?
        .trim_end_matches(',');
    let challenge_bytes = BASE64
        .decode(challenge_b64)
        .map_err(|e| EngineError::Io(format!("invalid NTLM challenge base64: {e}")))?;
    let parsed = ntlmclient::Message::try_from(challenge_bytes.as_slice())
        .map_err(|e| EngineError::Io(format!("failed decoding NTLM challenge: {e}")))?;
    let ntlmclient::Message::Challenge(challenge) = parsed else {
        return Err(EngineError::Io(
            "expected NTLM Type 2 Challenge message".to_owned(),
        ));
    };
    let target_info_bytes: Vec<u8> = challenge
        .target_information
        .iter()
        .flat_map(|ie| ie.to_bytes())
        .collect();
    let (domain, username) = split_domain_username(raw_username);
    let creds = ntlmclient::Credentials {
        username,
        password: password.to_owned(),
        domain,
    };
    let resp = ntlmclient::respond_challenge_ntlm_v2(
        challenge.challenge,
        &target_info_bytes,
        ntlmclient::get_ntlm_time(),
        &creds,
    );
    let auth_flags = ntlmclient::Flags::NEGOTIATE_UNICODE | ntlmclient::Flags::NEGOTIATE_NTLM;
    let auth_msg = resp.to_message(&creds, workstation.trim(), auth_flags);
    let bytes = auth_msg
        .to_bytes()
        .map_err(|e| EngineError::Io(format!("failed encoding NTLM Type 3 message: {e}")))?;
    Ok(format!("NTLM {}", BASE64.encode(bytes)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use reqwest::header::HeaderValue;

    #[test]
    fn parses_www_authenticate_with_strongest_scheme_priority() {
        let mut headers = HeaderMap::new();
        headers.append(WWW_AUTHENTICATE, HeaderValue::from_static("Basic realm=\"x\""));
        headers.append(WWW_AUTHENTICATE, HeaderValue::from_static("NTLM"));
        assert_eq!(
            parse_www_authenticate(&headers).map(|(k, _)| k),
            Some(AuthChallengeKind::Ntlm)
        );
        headers.append(
            WWW_AUTHENTICATE,
            HeaderValue::from_static(r#"Digest realm="r", nonce="n""#),
        );
        assert_eq!(
            parse_www_authenticate(&headers).map(|(k, _)| k),
            Some(AuthChallengeKind::Digest)
        );
    }

    #[test]
    fn builds_digest_header_matching_rfc_vector() {
        let challenge = r#"Digest realm="http-auth@example.org", qop="auth, auth-int", algorithm=MD5, nonce="7ypf/xlj9XXwfDPEoM4URrv/xwf94BcCAzFZH4GiTo0v", opaque="FQhe/qaU925kfnzjCev0ciny7QMkPqMAFRtzCUYo5tdS""#;
        let hdr = build_digest_authorization(
            challenge,
            "Mufasa",
            "Circle of Life",
            "/dir/index.html",
            Some("f2/wE4q74E6zIJEtWaHKaf5wv/H5QzzpXusqGemxURZJ"),
        )
        .expect("digest header");
        assert!(hdr.starts_with(r#"Digest username="Mufasa""#));
        assert!(hdr.contains(r#"response="8ca523f5e9506fed4657c9700eebdbec""#));
    }

    #[test]
    fn builds_ntlm_type1_and_splits_domain_username() {
        let (domain, user) = split_domain_username(r"CORP\alice");
        assert_eq!(domain, "CORP");
        assert_eq!(user, "alice");
        let type1 = build_ntlm_type1_header(&domain, "WORKSTATION").expect("type1");
        assert!(type1.starts_with("NTLM "));
        let decoded = BASE64
            .decode(type1.trim_start_matches("NTLM "))
            .expect("valid base64");
        assert!(decoded.starts_with(b"NTLMSSP\0"));
        assert_eq!(request_uri_for_url("https://example.com/a/b.zip?v=1"), "/a/b.zip?v=1");
    }
}
