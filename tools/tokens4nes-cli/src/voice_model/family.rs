//! A conservative split by connected components of attested spelling variants.
use std::collections::BTreeMap;

fn root(parent: &mut [usize], mut i: usize) -> usize {
    while parent[i] != i {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}

pub(super) fn keys<'a>(words: impl Iterator<Item = &'a str>) -> BTreeMap<&'a str, &'a str> {
    let mut index: BTreeMap<_, usize> = words.map(|s| (s, 0)).collect();
    for (i, id) in index.values_mut().enumerate() {
        *id = i;
    }
    let names: Vec<_> = index.keys().copied().collect();
    let mut parent: Vec<_> = (0..names.len()).collect();
    for (&word, &i) in &index {
        let mut join = |stem: &str| {
            if stem.len() >= 2
                && let Some(&j) = index.get(stem)
            {
                let a = root(&mut parent, i);
                let b = root(&mut parent, j);
                parent[a.max(b)] = a.min(b);
            }
        };
        // Eligible words are lowercase ASCII. Join every attested analysis
        // so an ambiguous word cannot bridge two different partitions.
        for ending in ["s", "es", "ed", "er", "est", "ing"] {
            let Some(base) = word.strip_suffix(ending) else {
                continue;
            };
            join(base);
            if ending == "s" {
                continue;
            }
            if let Some(stem) = base.strip_suffix('i') {
                join(&format!("{stem}y"));
            }
            if ending == "es" {
                continue;
            }
            join(&format!("{base}e"));
            let b = base.as_bytes();
            if b.len() > 2
                && b[b.len() - 1] == b[b.len() - 2]
                && !b"aeiou".contains(&b[b.len() - 1])
            {
                join(&base[..base.len() - 1]);
            }
        }
    }
    index
        .into_iter()
        .map(|(word, i)| (word, names[root(&mut parent, i)]))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn families_are_transitive_and_order_independent() {
        let words = [
            "running", "runs", "run", "happiest", "happier", "happy", "lake", "lakes", "baking",
            "baked", "bake", "studies", "study", "studied", "foo", "foot",
        ];
        let map = keys(words.into_iter());
        assert_eq!(map, keys(words.into_iter().rev()));
        for family in [
            &words[0..3],
            &words[3..6],
            &words[6..8],
            &words[8..11],
            &words[11..14],
        ] {
            assert!(
                family
                    .iter()
                    .all(|w| map[*w] == *family.iter().min().unwrap())
            );
        }
        assert_ne!(map["foo"], map["foot"]);
    }
}
