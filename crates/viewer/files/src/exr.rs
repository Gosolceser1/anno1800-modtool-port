//! Reads OpenEXR pictures of half floats in lines, not packed: the colour tables of Anno 117. The twin of
//! app/exr_image.py.
//!
//! MISSING: packed ones. Seven tables for portraits are, and no light of a place names one of those.
use std::collections::HashMap;

const TILED: u32 = 0x200;
const HALF: u32 = 1;
const LINE_HEAD: usize = 8; // its number and its length

/// The top left part of the picture in this *size*: red, green and blue of each pixel as half floats, line by line.
pub fn top_left(file: &[u8], size: [usize; 2]) -> Result<Vec<u8>, String> {
    let damaged = || "a damaged EXR picture".to_owned();
    if !file.starts_with(b"v/1\x01") {
        return Err("no EXR picture".into());
    }
    if number(file, 4).ok_or_else(damaged)? & TILED != 0 {
        return Err("an EXR picture in tiles".into());
    }
    let (told, lines) = told(file).ok_or_else(damaged)?;
    if told.get("compression") != Some(&&[0][..]) {
        return Err("a packed EXR picture".into());
    }
    let window = told.get("dataWindow").ok_or_else(damaged)?;
    let side = |at: usize| Some(i64::from(number(window, at)? as i32));
    let long = |from: usize, to: usize| usize::try_from(side(to)? - side(from)? + 1).ok();
    let (across, down) = long(0, 8).zip(long(4, 12)).ok_or_else(damaged)?;
    if across < size[0] || down < size[1] {
        return Err(format!("the picture is {across} x {down}, smaller than its table"));
    }
    let names = channels(told.get("channels").ok_or_else(damaged)?)?;
    let mut places = [0; 3];
    for (place, name) in places.iter_mut().zip(["R", "G", "B"]) {
        *place = names
            .iter()
            .position(|own| own == name)
            .ok_or(format!("an EXR picture without {name}"))?;
    }
    let mut found = Vec::with_capacity(size[0] * size[1] * 6);
    for line in 0..size[1] {
        let start = file
            .get(lines + 8 * line..)
            .and_then(|rest| rest.first_chunk::<8>())
            .ok_or_else(damaged)?;
        let start = usize::try_from(u64::from_le_bytes(*start)).map_err(|_| damaged())?;
        let plane = |place: usize| {
            let start = start.checked_add(LINE_HEAD + place * across * 2)?;
            file.get(start..start.checked_add(size[0] * 2)?)
        };
        let [Some(red), Some(green), Some(blue)] = places.map(plane) else { return Err(damaged()) };
        for at in (0..size[0] * 2).step_by(2) {
            for own in [red, green, blue] {
                found.extend_from_slice(&own[at..at + 2]);
            }
        }
    }
    Ok(found)
}

fn number(own: &[u8], at: usize) -> Option<u32> {
    own.get(at..)?.first_chunk().map(|raw| u32::from_le_bytes(*raw))
}

/// The name that begins at *at*, and where the next thing does.
fn name(own: &[u8], at: usize) -> Option<(&str, usize)> {
    let rest = own.get(at..)?;
    let end = rest.iter().position(|&letter| letter == 0)?;
    Some((std::str::from_utf8(&rest[..end]).ok()?, at + end + 1))
}

/// What the head tells, by name, and where the list of the lines begins.
fn told(file: &[u8]) -> Option<(HashMap<&str, &[u8]>, usize)> {
    let (mut found, mut at) = (HashMap::new(), 8);
    while *file.get(at)? != 0 {
        let (own, after) = name(file, at)?;
        let (_, after) = name(file, after)?;
        let start = after + 4;
        let end = start.checked_add(number(file, after)? as usize)?;
        found.insert(own, file.get(start..end)?);
        at = end;
    }
    Some((found, at + 1))
}

/// The names in the order in which each line has them.
fn channels(table: &[u8]) -> Result<Vec<String>, String> {
    let damaged = "a damaged EXR picture";
    let (mut names, mut at) = (Vec::new(), 0);
    while *table.get(at).ok_or(damaged)? != 0 {
        let (own, after) = name(table, at).ok_or(damaged)?;
        let told = [0, 8, 12].map(|part| number(table, after + part));
        if told != [Some(HALF), Some(1), Some(1)] {
            return Err(format!(
                "the channel {own} of an EXR picture is not in half floats for each pixel"
            ));
        }
        names.push(own.to_owned());
        at = after + 16;
    }
    Ok(names)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A picture of 3 x 2 pixels; a pixel's half floats are 100 * line + 10 * column + channel.
    fn picture(packing: u8, kind: u32) -> Vec<u8> {
        let mut file = b"v/1\x01\x02\0\0\0".to_vec();
        let mut table = Vec::new();
        for name in [b"A\0", b"B\0", b"G\0", b"R\0"] {
            table.extend(name);
            for own in [kind, 0, 1, 1] {
                table.extend(own.to_le_bytes());
            }
        }
        table.push(0);
        let window: Vec<u8> = [0_i32, 0, 2, 1].iter().flat_map(|own| own.to_le_bytes()).collect();
        for (name, own) in
            [("channels", table), ("compression", vec![packing]), ("dataWindow", window)]
        {
            file.extend(name.as_bytes());
            file.extend(b"\0kind\0");
            file.extend((own.len() as u32).to_le_bytes());
            file.extend(own);
        }
        file.push(0);
        let first = file.len() + 16;
        for line in 0..2 {
            file.extend(((first + line * 32) as u64).to_le_bytes());
        }
        for line in 0..2_u16 {
            file.extend([0; 8]);
            for channel in 0..4 {
                for column in 0..3 {
                    file.extend((100 * line + 10 * column + channel).to_le_bytes());
                }
            }
        }
        file
    }

    #[test]
    fn the_top_left_part_in_red_green_and_blue() {
        let own = top_left(&picture(0, HALF), [2, 2]).unwrap();
        let own: Vec<u16> =
            own.as_chunks::<2>().0.iter().map(|two| u16::from_le_bytes([two[0], two[1]])).collect();
        assert_eq!(own, [3, 2, 1, 13, 12, 11, 103, 102, 101, 113, 112, 111]);
    }

    #[test]
    fn another_sort_is_refused_and_a_damaged_one_too() {
        let file = picture(0, HALF);
        assert!(top_left(&file, [4, 1]).is_err() && top_left(&file, [3, 3]).is_err());
        assert!(
            top_left(&picture(4, HALF), [1, 1]).is_err()
                && top_left(&picture(0, 2), [1, 1]).is_err()
        );
        assert!((0..file.len()).all(|end| top_left(&file[..end], [3, 2]).is_err()));
    }
}
