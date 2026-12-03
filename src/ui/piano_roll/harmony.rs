//! The piano roll's harmony readout (Honeydew's own): the chord or interval a set of keys makes, named. It only reads what
//! is written; it never writes a note.

const NAMES: [&str; 12] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
];

/// The semitone gaps up to an octave, named.
const INTERVALS: [&str; 13] = [
    "Unison",
    "Minor 2nd",
    "Major 2nd",
    "Minor 3rd",
    "Major 3rd",
    "Perfect 4th",
    "Tritone",
    "Perfect 5th",
    "Minor 6th",
    "Major 6th",
    "Minor 7th",
    "Major 7th",
    "Octave",
];

/// The chords known, by the pitch classes above the root (a bit set over 0..12, bit 0 the root) and the symbol after the
/// root's name, in the order they are preferred when a set reads as more than one.
const CHORDS: [(u16, &str); 20] = [
    (0b0000_1001_0001, ""),
    (0b0000_1000_1001, "m"),
    (0b0000_0100_1001, "dim"),
    (0b0001_0001_0001, "aug"),
    (0b0100_1001_0001, "7"),
    (0b1000_1001_0001, "maj7"),
    (0b0100_1000_1001, "m7"),
    (0b1000_1000_1001, "m(maj7)"),
    (0b0010_0100_1001, "dim7"),
    (0b0100_0100_1001, "m7b5"),
    (0b0010_1001_0001, "6"),
    (0b0010_1000_1001, "m6"),
    (0b0000_1001_0101, "add9"),
    (0b0000_1000_1101, "m(add9)"),
    (0b0100_1001_0101, "9"),
    (0b1000_1001_0101, "maj9"),
    (0b0100_1000_1101, "m9"),
    (0b0000_1000_0101, "sus2"),
    (0b0000_1010_0001, "sus4"),
    (0b0100_1010_0001, "7sus4"),
];

/// The name of what `keys` (MIDI notes, any order, any repeats) make: a chord (`Cmaj7`, `Am/C`) of three or more
/// pitch classes, or two keys' interval (`Perfect 5th`). `None` for fewer than two keys or a set that is no known chord.
pub fn name(keys: &[u8]) -> Option<String> {
    let mut sorted = keys.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    let bass = *sorted.first()?;
    let mut classes = 0_u16;
    for &k in &sorted {
        classes |= 1 << (k % 12);
    }
    match classes.count_ones() {
        0 | 1 => {
            let top = *sorted.last()?;
            let gap = usize::from(top - bass);
            (gap > 0 && gap % 12 == 0).then(|| INTERVALS[12].to_owned())
        }
        2 => {
            let top = *sorted.last()?;
            let gap = usize::from(top - bass) % 12;
            Some(INTERVALS[gap].to_owned())
        }
        _ => chord(classes, bass % 12),
    }
}

/// The chord the pitch classes `classes` make with `bass` lowest: a root whose chord is the whole set, the bass's own
/// first; named after the root, with `/bass` when the bass is another note.
fn chord(classes: u16, bass: u8) -> Option<String> {
    let relative = |root: u8| {
        let mut set = 0_u16;
        for pc in 0..12_u8 {
            if classes & (1 << pc) != 0 {
                set |= 1 << ((pc + 12 - root) % 12);
            }
        }
        set
    };
    let find = |root: u8| {
        let set = relative(root);
        CHORDS.iter().position(|&(bits, _)| bits == set)
    };
    let roots = (0..12_u8).filter(|&r| classes & (1 << r) != 0);
    let (root, which) = std::iter::once(bass)
        .chain(roots)
        .find_map(|r| find(r).map(|w| (r, w)))?;
    let mut text = format!("{}{}", NAMES[usize::from(root)], CHORDS[which].1);
    if root != bass {
        text.push('/');
        text.push_str(NAMES[usize::from(bass)]);
    }
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn triads_are_named_from_their_root() {
        assert_eq!(name(&[60, 64, 67]).as_deref(), Some("C"));
        assert_eq!(name(&[57, 60, 64]).as_deref(), Some("Am"));
        assert_eq!(name(&[62, 65, 68]).as_deref(), Some("Ddim"));
        assert_eq!(name(&[60, 64, 68]).as_deref(), Some("Caug"));
        assert_eq!(name(&[60, 62, 67]).as_deref(), Some("Csus2"));
        assert_eq!(name(&[60, 65, 67]).as_deref(), Some("Csus4"));
    }

    #[test]
    fn sevenths_and_extensions() {
        assert_eq!(name(&[60, 64, 67, 71]).as_deref(), Some("Cmaj7"));
        assert_eq!(name(&[67, 71, 74, 77]).as_deref(), Some("G7"));
        assert_eq!(name(&[57, 60, 64, 67]).as_deref(), Some("Am7"));
        assert_eq!(name(&[59, 62, 65, 69]).as_deref(), Some("Bm7b5"));
        assert_eq!(name(&[60, 64, 67, 74]).as_deref(), Some("Cadd9"));
        assert_eq!(name(&[60, 64, 67, 70, 74]).as_deref(), Some("C9"));
    }

    #[test]
    fn inversions_and_repeats_name_the_same_chord_over_the_bass() {
        assert_eq!(name(&[64, 67, 72]).as_deref(), Some("C/E"));
        assert_eq!(name(&[55, 60, 64]).as_deref(), Some("C/G"));
        // Octaves and order do not matter beyond which note is lowest.
        assert_eq!(name(&[72, 60, 67, 76, 64]).as_deref(), Some("C"));
    }

    #[test]
    fn an_ambiguous_set_reads_from_its_bass_first() {
        // C6 and Am7 are the same four notes: the bass says which.
        assert_eq!(name(&[60, 64, 67, 69]).as_deref(), Some("C6"));
        assert_eq!(name(&[57, 60, 64, 67]).as_deref(), Some("Am7"));
    }

    #[test]
    fn two_keys_make_an_interval_and_few_or_odd_sets_nothing() {
        assert_eq!(name(&[60, 67]).as_deref(), Some("Perfect 5th"));
        assert_eq!(name(&[67, 60]).as_deref(), Some("Perfect 5th"));
        assert_eq!(name(&[60, 64]).as_deref(), Some("Major 3rd"));
        assert_eq!(name(&[60, 72]).as_deref(), Some("Octave"));
        assert_eq!(name(&[60, 61]).as_deref(), Some("Minor 2nd"));
        assert_eq!(name(&[60]), None);
        assert_eq!(name(&[]), None);
        assert_eq!(name(&[60, 60]), None);
        assert_eq!(name(&[60, 61, 62, 63]), None);
    }
}
