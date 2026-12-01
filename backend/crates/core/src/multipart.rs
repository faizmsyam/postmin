//! RFC 7578 `multipart/form-data` assembly.
//!
//! Boundaries are derived from the content, not random: a re-run of the same request
//! produces the same bytes, which is what makes runner reports and tests comparable.

pub struct Part {
    pub name: String,
    pub value: Vec<u8>,
    /// Set for file parts; `value` then holds the raw bytes, not text.
    pub file_name: Option<String>,
    pub content_type: Option<String>,
}

impl Part {
    pub fn text(name: impl Into<String>, value: impl Into<String>) -> Self {
        Part {
            name: name.into(),
            value: value.into().into_bytes(),
            file_name: None,
            content_type: None,
        }
    }

    pub fn file(
        name: impl Into<String>,
        file_name: impl Into<String>,
        content_type: impl Into<String>,
        bytes: Vec<u8>,
    ) -> Self {
        Part {
            name: name.into(),
            value: bytes,
            file_name: Some(file_name.into()),
            content_type: Some(content_type.into()),
        }
    }
}

/// Content-derived boundary. FNV-1a: tiny, stable, no dependency.
pub fn boundary(parts: &[Part]) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut eat = |bytes: &[u8]| {
        for b in bytes {
            h ^= *b as u64;
            h = h.wrapping_mul(0x100_0000_01b3);
        }
    };
    for p in parts {
        eat(p.name.as_bytes());
        eat(p.file_name.as_deref().unwrap_or("").as_bytes());
        eat(&(p.value.len() as u64).to_le_bytes());
    }
    format!("----postmin{h:016x}")
}

/// Header names/values cannot contain CR/LF; a quote ends the quoted-string.
fn quoted(s: &str) -> String {
    s.replace('"', "%22").replace(['\r', '\n'], " ")
}

/// Returns `(content-type with boundary, body bytes)`.
pub fn build(parts: &[Part]) -> (String, Vec<u8>) {
    let b = boundary(parts);
    let mut out = Vec::new();
    for p in parts {
        out.extend_from_slice(format!("--{b}\r\n").as_bytes());
        let disposition = match &p.file_name {
            Some(f) => format!(
                "Content-Disposition: form-data; name=\"{}\"; filename=\"{}\"\r\n",
                quoted(&p.name),
                quoted(f)
            ),
            None => format!(
                "Content-Disposition: form-data; name=\"{}\"\r\n",
                quoted(&p.name)
            ),
        };
        out.extend_from_slice(disposition.as_bytes());
        if let Some(ct) = &p.content_type {
            out.extend_from_slice(format!("Content-Type: {}\r\n", quoted(ct)).as_bytes());
        }
        out.extend_from_slice(b"\r\n");
        out.extend_from_slice(&p.value);
        out.extend_from_slice(b"\r\n");
    }
    out.extend_from_slice(format!("--{b}--\r\n").as_bytes());
    (format!("multipart/form-data; boundary={b}"), out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_part_roundtrip_shape() {
        let (ct, body) = build(&[Part::text("user", "budi")]);
        let b = ct.strip_prefix("multipart/form-data; boundary=").unwrap();
        assert_eq!(ct, format!("multipart/form-data; boundary={b}"));
        let text = String::from_utf8(body).unwrap();
        assert!(text.starts_with(&format!("--{b}\r\n")));
        assert!(text.contains("Content-Disposition: form-data; name=\"user\"\r\n\r\nbudi\r\n"));
        assert!(text.ends_with(&format!("--{b}--\r\n")));
    }

    #[test]
    fn file_part_has_filename_and_content_type() {
        let (_, body) = build(&[Part::file("avatar", "a.png", "image/png", vec![0x89, 0x50])]);
        let text = String::from_utf8_lossy(&body);
        assert!(text.contains("name=\"avatar\"; filename=\"a.png\""));
        assert!(text.contains("Content-Type: image/png"));
        assert!(body.windows(2).any(|w| w == [0x89, 0x50]));
    }

    #[test]
    fn boundary_is_stable_and_quotes_are_escaped() {
        let a = build(&[Part::text("we\"ird", "1")]).0;
        let b = build(&[Part::text("we\"ird", "1")]).0;
        assert_eq!(a, b, "boundary diturunkan dari isi, jadi deterministik");
        let c = build(&[Part::text("x", "2")]).0;
        assert_ne!(a, c);
        let (_, body) = build(&[Part::text("we\"ird", "1")]);
        assert!(String::from_utf8_lossy(&body).contains("name=\"we%22ird\""));
    }
}
