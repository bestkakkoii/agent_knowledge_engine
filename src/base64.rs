use crate::error::{Result, invalid};

pub fn decode_base64(text: &str) -> Result<Vec<u8>> {
    let bytes = text.as_bytes();
    if bytes.is_empty() {
        return Ok(Vec::new());
    }
    if bytes.len() % 4 != 0 {
        return Err(invalid(
            "base64",
            "Base64 input must be padded groups of four.",
        ));
    }
    fn value(byte: u8) -> Result<u8> {
        match byte {
            b'A'..=b'Z' => Ok(byte - b'A'),
            b'a'..=b'z' => Ok(byte - b'a' + 26),
            b'0'..=b'9' => Ok(byte - b'0' + 52),
            b'+' => Ok(62),
            b'/' => Ok(63),
            _ => Err(invalid(
                "base64",
                "Base64 input contains a non-alphabet byte.",
            )),
        }
    }
    let mut out = Vec::with_capacity(bytes.len() / 4 * 3);
    let mut index = 0;
    while index < bytes.len() {
        let pad = (bytes[index + 2] == b'=') as usize + (bytes[index + 3] == b'=') as usize;
        if pad == 1 && bytes[index + 2] == b'=' {
            return Err(invalid("base64", "Base64 padding is misplaced."));
        }
        if index + 4 != bytes.len() && pad != 0 {
            return Err(invalid("base64", "Base64 padding must be terminal."));
        }
        let first = value(bytes[index])?;
        let second = value(bytes[index + 1])?;
        let third = if bytes[index + 2] == b'=' {
            0
        } else {
            value(bytes[index + 2])?
        };
        let fourth = if bytes[index + 3] == b'=' {
            0
        } else {
            value(bytes[index + 3])?
        };
        out.push((first << 2) | (second >> 4));
        if pad < 2 {
            out.push((second << 4) | (third >> 2));
        }
        if pad < 1 {
            out.push((third << 6) | fourth);
        }
        index += 4;
    }
    Ok(out)
}

pub fn encode_base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    let mut index = 0;
    while index + 3 <= bytes.len() {
        let value = ((bytes[index] as u32) << 16)
            | ((bytes[index + 1] as u32) << 8)
            | bytes[index + 2] as u32;
        out.push(ALPHABET[((value >> 18) & 63) as usize] as char);
        out.push(ALPHABET[((value >> 12) & 63) as usize] as char);
        out.push(ALPHABET[((value >> 6) & 63) as usize] as char);
        out.push(ALPHABET[(value & 63) as usize] as char);
        index += 3;
    }
    let rest = bytes.len() - index;
    if rest == 1 {
        let value = (bytes[index] as u32) << 16;
        out.push(ALPHABET[((value >> 18) & 63) as usize] as char);
        out.push(ALPHABET[((value >> 12) & 63) as usize] as char);
        out.push('=');
        out.push('=');
    } else if rest == 2 {
        let value = ((bytes[index] as u32) << 16) | ((bytes[index + 1] as u32) << 8);
        out.push(ALPHABET[((value >> 18) & 63) as usize] as char);
        out.push(ALPHABET[((value >> 12) & 63) as usize] as char);
        out.push(ALPHABET[((value >> 6) & 63) as usize] as char);
        out.push('=');
    }
    out
}

pub fn evidence_bytes(encoding: &str, body: &str) -> Result<Vec<u8>> {
    match encoding {
        "utf8" => Ok(body.as_bytes().to_vec()),
        "base64" => decode_base64(body),
        _ => Err(invalid("evidence", "Encoding must be utf8 or base64.")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_round_trip_includes_padding() {
        for sample in [b"" as &[u8], b"f", b"fo", b"foo", b"knowledge"] {
            let encoded = encode_base64(sample);
            assert_eq!(decode_base64(&encoded).expect("decode"), sample);
        }
        assert!(decode_base64("====").is_err());
    }
}
