//! What two texts have different, line by line, as a unified diff. It finds the same lines as difflib of Python, which
//! takes the longest run of equal lines first, then what is before and after it.
use std::collections::HashMap;

/// In a text of so many lines those that are more than one of a hundred are not looked for.
const MANY: usize = 200;

/// The lines of a text, each with its end.
pub fn lines(text: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let (mut start, mut letters) = (0, text.char_indices().peekable());
    while let Some((at, letter)) = letters.next() {
        let is_end = matches!(
            letter,
            '\n' | '\r' | '\x0b' | '\x0c' | '\x1c'..='\x1e' | '\u{85}' | '\u{2028}' | '\u{2029}'
        );
        if !is_end {
            continue;
        }
        let mut end = at + letter.len_utf8();
        if letter == '\r' && letters.next_if(|own| own.1 == '\n').is_some() {
            end += 1;
        }
        found.push(&text[start..end]);
        start = end;
    }
    if start < text.len() {
        found.push(&text[start..]);
    }
    found
}

/// A run of equal lines: where it begins in both texts and how long it is.
type Run = (usize, usize, usize);

struct Both<'a> {
    old: &'a [&'a str],
    new: &'a [&'a str],
    /// Where each line of the new text stands.
    places: HashMap<&'a str, Vec<usize>>,
}

impl Both<'_> {
    fn longest(&self, old: (usize, usize), new: (usize, usize)) -> Run {
        let (mut from, mut other, mut long) = (old.0, new.0, 0);
        let mut lengths: HashMap<usize, usize> = HashMap::new();
        for at in old.0..old.1 {
            let mut now = HashMap::new();
            let places = self.places.get(self.old[at]).map_or(&[][..], Vec::as_slice);
            let first = places.partition_point(|&own| own < new.0);
            for &place in places[first..].iter().take_while(|&&own| own < new.1) {
                let own = place.checked_sub(1).and_then(|own| lengths.get(&own)).unwrap_or(&0) + 1;
                now.insert(place, own);
                if own > long {
                    (from, other, long) = (at + 1 - own, place + 1 - own, own);
                }
            }
            lengths = now;
        }
        while from > old.0 && other > new.0 && self.old[from - 1] == self.new[other - 1] {
            (from, other, long) = (from - 1, other - 1, long + 1);
        }
        while from + long < old.1
            && other + long < new.1
            && self.old[from + long] == self.new[other + long]
        {
            long += 1;
        }
        (from, other, long)
    }

    /// All runs in their order, and one of no length at the end.
    fn runs(&self) -> Vec<Run> {
        let mut open = vec![((0, self.old.len()), (0, self.new.len()))];
        let mut found = Vec::new();
        while let Some((old, new)) = open.pop() {
            let own = self.longest(old, new);
            let (from, other, long) = own;
            if long > 0 {
                found.push(own);
                if old.0 < from && new.0 < other {
                    open.push(((old.0, from), (new.0, other)));
                }
                if from + long < old.1 && other + long < new.1 {
                    open.push(((from + long, old.1), (other + long, new.1)));
                }
            }
        }
        found.sort_unstable();
        let mut runs: Vec<Run> = Vec::new();
        for own in found {
            match runs.last_mut() {
                Some(last) if last.0 + last.2 == own.0 && last.1 + last.2 == own.1 => {
                    last.2 += own.2
                }
                _ => runs.push(own),
            }
        }
        runs.push((self.old.len(), self.new.len(), 0));
        runs
    }
}

/// Lines of the old text and those of the new one in their place.
#[derive(Clone, Copy)]
struct Part {
    is_same: bool,
    old: (usize, usize),
    new: (usize, usize),
}

fn parts(runs: &[Run]) -> Vec<Part> {
    let (mut old, mut new, mut found) = (0, 0, Vec::new());
    for &(from, other, long) in runs {
        if old < from || new < other {
            found.push(Part { is_same: false, old: (old, from), new: (new, other) });
        }
        (old, new) = (from + long, other + long);
        if long > 0 {
            found.push(Part { is_same: true, old: (from, old), new: (other, new) });
        }
    }
    found
}

/// Those that stand together, with *around* equal lines before and after them.
fn groups(mut parts: Vec<Part>, around: usize) -> Vec<Vec<Part>> {
    if let Some(own) = parts.first_mut().filter(|own| own.is_same) {
        own.old.0 = own.old.0.max(own.old.1.saturating_sub(around));
        own.new.0 = own.new.0.max(own.new.1.saturating_sub(around));
    }
    if let Some(own) = parts.last_mut().filter(|own| own.is_same) {
        own.old.1 = own.old.1.min(own.old.0 + around);
        own.new.1 = own.new.1.min(own.new.0 + around);
    }
    let (mut found, mut group) = (Vec::new(), Vec::new());
    for mut own in parts {
        if own.is_same && own.old.1 - own.old.0 > 2 * around {
            let old = (own.old.0, own.old.1.min(own.old.0 + around));
            let new = (own.new.0, own.new.1.min(own.new.0 + around));
            group.push(Part { is_same: true, old, new });
            found.push(std::mem::take(&mut group));
            own.old.0 = own.old.0.max(own.old.1.saturating_sub(around));
            own.new.0 = own.new.0.max(own.new.1.saturating_sub(around));
        }
        group.push(own);
    }
    if !group.is_empty() && !(group.len() == 1 && group[0].is_same) {
        found.push(group);
    }
    found
}

fn range((start, stop): (usize, usize)) -> String {
    match stop - start {
        1 => format!("{}", start + 1),
        0 => format!("{start},0"),
        long => format!("{},{long}", start + 1),
    }
}

/// The unified diff of two texts of *lines* with the *names* of both; *around* equal lines stand by each change.
/// Empty: they are the same.
pub fn unified(old: &[&str], new: &[&str], names: [&str; 2], around: usize) -> Vec<String> {
    let mut places: HashMap<&str, Vec<usize>> = HashMap::new();
    for (at, line) in new.iter().enumerate() {
        places.entry(line).or_default().push(at);
    }
    if new.len() >= MANY {
        places.retain(|_, own| own.len() <= new.len() / 100 + 1);
    }
    let runs = Both { old, new, places }.runs();
    let mut found = Vec::new();
    for group in groups(parts(&runs), around) {
        if found.is_empty() {
            found.extend([format!("--- {}\n", names[0]), format!("+++ {}\n", names[1])]);
        }
        let (first, last) = (group[0], group[group.len() - 1]);
        let (before, after) = (range((first.old.0, last.old.1)), range((first.new.0, last.new.1)));
        found.push(format!("@@ -{before} +{after} @@\n"));
        for own in group {
            if own.is_same {
                found.extend(old[own.old.0..own.old.1].iter().map(|line| format!(" {line}")));
                continue;
            }
            found.extend(old[own.old.0..own.old.1].iter().map(|line| format!("-{line}")));
            found.extend(new[own.new.0..own.new.1].iter().map(|line| format!("+{line}")));
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_keep_their_ends() {
        assert_eq!(lines("a\r\nb\rc\n\nd"), ["a\r\n", "b\r", "c\n", "\n", "d"]);
        assert!(lines("").is_empty());
    }

    #[test]
    fn changes_stand_with_the_lines_around_them() {
        let (old, new) = ("a\nb\nc\nd\ne\nf\ng\nh\ni\n", "a\nb\nX\nd\ne\nf\ng\nh\ni\nj\n");
        let own = unified(&lines(old), &lines(new), ["one", "two"], 1);
        let told = "--- one\n+++ two\n@@ -2,3 +2,3 @@\n b\n-c\n+X\n d\n@@ -9 +9,2 @@\n i\n+j\n";
        assert_eq!(own.concat(), told);
        assert!(unified(&lines(old), &lines(old), ["", ""], 2).is_empty());
        assert_eq!(unified(&[], &["x\n"], ["a", "b"], 2)[2], "@@ -0,0 +1 @@\n");
    }
}
