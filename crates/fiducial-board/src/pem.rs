//! A PEM certificate as DER, without an allocator: the provisioned CA is stored
//! as text, and a TLS stack that checks a chain wants the bytes.

/// The first PEM block of `pem` decoded into `out`; the length of the DER, or
/// `None` if there is no block, it is not base64, or `out` is too small.
pub fn to_der(pem: &[u8], out: &mut [u8]) -> Option<usize> {
    let mut acc: u32 = 0;
    let mut bits = 0u32;
    let mut n = 0usize;
    let mut in_block = false;
    for line in pem.split(|&b| b == b'\n') {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        if line.starts_with(b"-----BEGIN") {
            if in_block {
                return None;
            }
            in_block = true;
            continue;
        }
        if line.starts_with(b"-----END") {
            return (in_block && n > 0).then_some(n);
        }
        if !in_block {
            continue;
        }
        for &c in line {
            let v = match c {
                b'A'..=b'Z' => c - b'A',
                b'a'..=b'z' => c - b'a' + 26,
                b'0'..=b'9' => c - b'0' + 52,
                b'+' => 62,
                b'/' => 63,
                b'=' => break,
                b' ' | b'\t' => continue,
                _ => return None,
            };
            acc = (acc << 6) | u32::from(v);
            bits += 6;
            if bits >= 8 {
                bits -= 8;
                *out.get_mut(n)? = (acc >> bits) as u8;
                n += 1;
                acc &= (1 << bits) - 1;
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_block_decodes_and_the_rest_is_refused() {
        let pem =
            b"junk\n-----BEGIN CERTIFICATE-----\r\nAQID\r\nBAU=\r\n-----END CERTIFICATE-----\n";
        let mut out = [0u8; 8];
        assert_eq!(to_der(pem, &mut out), Some(5));
        assert_eq!(&out[..5], &[1, 2, 3, 4, 5]);
        assert_eq!(to_der(pem, &mut [0u8; 4]), None);
        assert_eq!(to_der(b"AQID", &mut out), None);
        assert_eq!(
            to_der(b"-----BEGIN X-----\n!!!\n-----END X-----\n", &mut out),
            None
        );
        assert_eq!(
            to_der(b"-----BEGIN X-----\n-----END X-----\n", &mut out),
            None
        );
    }
}
