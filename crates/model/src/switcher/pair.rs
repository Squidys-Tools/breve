//! Telling which window is which between two lists of the same windows that share no id.

/// For each of `ours`, the one of `theirs` that is the same window: windows of one name are taken
/// in the order they came, which both lists keep.
pub fn pair<N: PartialEq>(ours: &[N], theirs: &[N]) -> Vec<Option<usize>> {
    (ours.iter().enumerate())
        .map(|(at, name)| {
            let before = ours[..at].iter().filter(|other| *other == name).count();
            (theirs.iter().enumerate())
                .filter(|(_, other)| *other == name)
                .nth(before)
                .map(|(at, _)| at)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_of_one_name_pair_in_order_and_a_missing_one_with_none() {
        let ours = ["files", "term", "term", "web"];
        let theirs = ["term", "bar", "files", "term"];
        assert_eq!(pair(&ours, &theirs), [Some(2), Some(0), Some(3), None]);
    }
}
