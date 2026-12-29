use crate::error::PlaybookError;
use bill_domain::BasisPoints;

/// Integer median of a non-empty sorted slice.
/// Odd length uses the middle element; even length uses `(a + b) / 2` toward zero.
pub fn integer_median_sorted(sorted: &[i128]) -> Option<i128> {
    if sorted.is_empty() {
        return None;
    }
    let n = sorted.len();
    if n % 2 == 1 {
        Some(sorted[n / 2])
    } else {
        let left = sorted[n / 2 - 1];
        let right = sorted[n / 2];
        left.checked_add(right).map(|sum| sum / 2)
    }
}

/// Copy, sort, then take the integer median.
pub fn integer_median(values: &[i128]) -> Option<i128> {
    if values.is_empty() {
        return None;
    }
    let mut sorted = values.to_vec();
    sorted.sort_unstable();
    integer_median_sorted(&sorted)
}

/// Median absolute deviation of `values` around `median`.
pub fn integer_mad(values: &[i128], median: i128) -> Result<i128, PlaybookError> {
    if values.is_empty() {
        return Ok(0);
    }
    let mut deviations = Vec::with_capacity(values.len());
    for value in values {
        let delta = value
            .checked_sub(median)
            .ok_or(PlaybookError::IntegerOverflow)?;
        deviations.push(delta.checked_abs().ok_or(PlaybookError::IntegerOverflow)?);
    }
    integer_median(&deviations).ok_or(PlaybookError::IntegerOverflow)
}

/// Half-away-from-zero rounding of `num * 10000 / denom` into basis points.
/// Returns `None` when `denom == 0` so callers never divide by zero.
pub fn div_round_half_away_bps(
    num: i128,
    denom: i128,
) -> Result<Option<BasisPoints>, PlaybookError> {
    if denom == 0 {
        return Ok(None);
    }
    let scaled = num
        .checked_mul(10_000)
        .ok_or(PlaybookError::IntegerOverflow)?;
    let half = denom / 2;
    let adjusted = if num >= 0 {
        scaled.checked_add(half)
    } else {
        scaled.checked_sub(half)
    }
    .ok_or(PlaybookError::IntegerOverflow)?;
    let bps_i128 = adjusted / denom;
    let bps = i32::try_from(bps_i128).map_err(|_| PlaybookError::IntegerOverflow)?;
    Ok(Some(BasisPoints { bps }))
}

pub fn checked_add(left: i128, right: i128) -> Result<i128, PlaybookError> {
    left.checked_add(right)
        .ok_or(PlaybookError::IntegerOverflow)
}

pub fn checked_sub(left: i128, right: i128) -> Result<i128, PlaybookError> {
    left.checked_sub(right)
        .ok_or(PlaybookError::IntegerOverflow)
}

pub fn checked_mul(left: i128, right: i128) -> Result<i128, PlaybookError> {
    left.checked_mul(right)
        .ok_or(PlaybookError::IntegerOverflow)
}

pub fn abs_diff(left: i128, right: i128) -> Result<i128, PlaybookError> {
    left.checked_sub(right)
        .and_then(i128::checked_abs)
        .ok_or(PlaybookError::IntegerOverflow)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn median_odd_and_even() {
        assert_eq!(integer_median(&[3, 1, 2]), Some(2));
        assert_eq!(integer_median(&[1, 2, 3, 4]), Some(2));
        assert_eq!(integer_median(&[]), None);
    }

    #[test]
    fn mad_of_identical_values_is_zero() {
        assert_eq!(integer_mad(&[100, 100, 100], 100).expect("mad"), 0);
    }

    #[test]
    fn bps_half_away_and_zero_denom() {
        let half = div_round_half_away_bps(1, 2).expect("ok").expect("some");
        assert_eq!(half.bps, 5000);
        assert_eq!(div_round_half_away_bps(1, 0).expect("ok"), None);
        let neg = div_round_half_away_bps(-1, 2).expect("ok").expect("some");
        assert_eq!(neg.bps, -5000);
    }
}
