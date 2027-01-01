//! Numbers that the instructions of an exe hold or take from its memory.
use crate::program::Program;

fn four(code: &[u8], at: usize) -> Option<[u8; 4]> {
    code.get(at..at.checked_add(4)?)?.try_into().ok()
}

/// The four bytes at each place *at* in *code*, which is looked for at *address* first; ?? stands for any byte.
pub(crate) fn written<const N: usize>(
    program: &Program,
    address: u64,
    code: &str,
    at: [usize; N],
) -> Option<[[u8; 4]; N]> {
    let (_, code) = program.located(address, code)?;
    let found = at.map(|at| four(&code, at));
    found.iter().all(Option::is_some).then(|| found.map(Option::unwrap_or_default))
}

/// The numbers that loads in *code* take, by where each of their distances ends. None: also when one of these places
/// does not end four bytes that may be anything, so that a miscounted place is never a number.
pub(crate) fn loads<const N: usize>(
    program: &Program,
    address: u64,
    code: &str,
    ends: [usize; N],
) -> Option<[f64; N]> {
    ends.iter().all(|end| is_distance(code, *end)).then_some(())?;
    let (at, code) = program.located(address, code)?;
    let found = ends.map(|end| pointed(program, at, &code, end, end).map(float));
    found.iter().all(Option::is_some).then(|| found.map(Option::unwrap_or_default))
}

/// Whether the four bytes before *end* may be anything in that pattern.
fn is_distance(pattern: &str, end: usize) -> bool {
    let digits: String = pattern.split_whitespace().collect();
    let four = end.checked_sub(4).and_then(|start| digits.get(2 * start..2 * end));
    four.is_some_and(|own| own.bytes().all(|own| own == b'?'))
}

/// The address that an instruction in *code*, itself at *start*, points to. Its distance ends at *end*, the
/// instruction at *next*.
pub(crate) fn place(start: u64, code: &[u8], end: usize, next: usize) -> Option<u64> {
    let away = i32::from_le_bytes(four(code, end.checked_sub(4)?)?);
    (start + next as u64).checked_add_signed(away.into())
}

/// The bytes in memory at that address.
pub(crate) fn pointed<const N: usize>(
    program: &Program,
    start: u64,
    code: &[u8],
    end: usize,
    next: usize,
) -> Option<[u8; N]> {
    program.exactly(place(start, code, end, next)?)
}

pub(crate) fn float(own: [u8; 4]) -> f64 {
    f32::from_le_bytes(own).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_distance_ends_where_its_bytes_do() {
        let code = "f30f590d????????f30f58f1";
        assert_eq!(
            [4, 7, 8, 9, 12, 40].map(|end| is_distance(code, end)),
            [false, false, true, false, false, false]
        );
        assert!(is_distance("f3 0f 59 0d ?? ?? ?? ??", 8) && !is_distance(code, 3));
    }
}
