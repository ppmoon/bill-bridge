use bill_domain::LocalDate;

const ID_WEIGHTS: [u32; 17] = [7, 9, 10, 5, 8, 4, 2, 1, 6, 3, 7, 9, 10, 5, 8, 4, 2];
const ID_CHECK_MAP: [u8; 11] = *b"10X98765432";

/// Luhn checksum over ASCII digits. Empty input is rejected.
pub fn luhn_valid(digits: &[u8]) -> bool {
    if digits.is_empty() || !digits.iter().all(u8::is_ascii_digit) {
        return false;
    }
    let mut sum = 0u32;
    let mut double = false;
    for digit in digits.iter().rev() {
        let mut n = u32::from(*digit - b'0');
        if double {
            n *= 2;
            if n > 9 {
                n -= 9;
            }
        }
        sum += n;
        double = !double;
    }
    sum % 10 == 0
}

/// GB 11643-1999 18-digit citizen ID: birth date + modulo-11 check digit.
pub fn gb11643_valid(id: &str) -> bool {
    let bytes = id.as_bytes();
    if bytes.len() != 18 {
        return false;
    }
    if !bytes[..17].iter().all(u8::is_ascii_digit) {
        return false;
    }
    let check = bytes[17];
    if !(check.is_ascii_digit() || check == b'X' || check == b'x') {
        return false;
    }
    if !valid_id_birth_date(&bytes[6..14]) {
        return false;
    }
    let mut sum = 0u32;
    for (i, digit) in bytes[..17].iter().enumerate() {
        sum += u32::from(*digit - b'0') * ID_WEIGHTS[i];
    }
    let expected = ID_CHECK_MAP[(sum % 11) as usize];
    expected == check.to_ascii_uppercase()
}

fn valid_id_birth_date(yyyymmdd: &[u8]) -> bool {
    if yyyymmdd.len() != 8 || !yyyymmdd.iter().all(u8::is_ascii_digit) {
        return false;
    }
    let iso = format!(
        "{}-{}-{}",
        std::str::from_utf8(&yyyymmdd[0..4]).unwrap_or(""),
        std::str::from_utf8(&yyyymmdd[4..6]).unwrap_or(""),
        std::str::from_utf8(&yyyymmdd[6..8]).unwrap_or("")
    );
    LocalDate::parse(&iso).is_ok()
}

/// Compute the GB 11643 check character for a 17-digit body. Test helper and encoder.
pub fn gb11643_check_digit(body17: &str) -> Option<char> {
    let bytes = body17.as_bytes();
    if bytes.len() != 17 || !bytes.iter().all(u8::is_ascii_digit) {
        return None;
    }
    let mut sum = 0u32;
    for (i, digit) in bytes.iter().enumerate() {
        sum += u32::from(*digit - b'0') * ID_WEIGHTS[i];
    }
    Some(ID_CHECK_MAP[(sum % 11) as usize] as char)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn luhn_accepts_visa_test_pan_and_rejects_off_by_one() {
        assert!(luhn_valid(b"4111111111111111"));
        assert!(!luhn_valid(b"4111111111111112"));
        assert!(!luhn_valid(b"1234567890123456"));
    }

    #[test]
    fn gb11643_accepts_valid_id_and_rejects_bad_checksum_or_date() {
        let body = "11010119900307851";
        let check = gb11643_check_digit(body).unwrap();
        let id = format!("{body}{check}");
        assert!(gb11643_valid(&id));

        let mut bad = id.clone();
        bad.replace_range(17..18, if check == '0' { "1" } else { "0" });
        assert!(!gb11643_valid(&bad));

        assert!(!gb11643_valid("11010119901307851X"));
        assert!(!gb11643_valid("202601011234567890"));
    }
}
