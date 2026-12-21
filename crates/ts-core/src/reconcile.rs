use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Keep(usize),
    Fresh,
}

pub fn plan(old_keys: &[Option<&str>], new_keys: &[Option<&str>]) -> Vec<Slot> {
    let keyed = old_keys.iter().chain(new_keys).any(Option::is_some);
    let aligned = old_keys.len() == new_keys.len() && old_keys.iter().zip(new_keys).all(|(a, b)| a == b);
    if !keyed || aligned {
        return (0..new_keys.len()).map(|i| if i < old_keys.len() { Slot::Keep(i) } else { Slot::Fresh }).collect();
    }
    let mut by_key: HashMap<&str, usize> = HashMap::new();
    let mut plain = Vec::new();
    for (i, key) in old_keys.iter().enumerate() {
        match key {
            Some(key) => {
                by_key.insert(*key, i);
            }
            None => plain.push(i),
        }
    }
    plain.reverse();
    new_keys
        .iter()
        .map(|key| {
            let from = match key {
                Some(key) => by_key.remove(key),
                None => plain.pop(),
            };
            match from {
                Some(i) => Slot::Keep(i),
                None => Slot::Fresh,
            }
        })
        .collect()
}

pub fn rove_to(here: i32, len: i32, step: i32) -> Option<i32> {
    if len <= 0 || here < 0 || here >= len {
        return None;
    }
    Some(here.saturating_add(step).clamp(0, len - 1))
}

#[cfg(kani)]
mod proofs {
    use super::*;

    #[kani::proof]
    fn rove_stays_inside_the_group() {
        let here = kani::any::<i32>();
        let len = kani::any::<i32>();
        let step = kani::any::<i32>();
        kani::assume(len > 0 && len <= 16 && here >= 0 && here < len);
        let to = rove_to(here, len, step).unwrap();
        assert!(to >= 0 && to < len);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use proptest::test_runner::{Config, RngSeed};

    fn cfg() -> Config {
        Config { cases: 128, failure_persistence: None, rng_seed: RngSeed::Fixed(0x5453_5553_0001), ..Config::default() }
    }

    fn key() -> impl Strategy<Value = Option<String>> {
        prop_oneof![Just(None), (0u8..6).prop_map(|n| Some(format!("k{n}")))]
    }

    fn keys() -> impl Strategy<Value = Vec<Option<String>>> {
        prop::collection::vec(key(), 0..8)
    }

    fn refs(keys: &[Option<String>]) -> Vec<Option<&str>> {
        keys.iter().map(|k| k.as_deref()).collect()
    }

    proptest! {
        #![proptest_config(cfg())]

        #[test]
        fn plan_uses_each_old_index_at_most_once(old in keys(), new in keys()) {
            let slots = plan(&refs(&old), &refs(&new));
            prop_assert_eq!(slots.len(), new.len());
            let mut seen = vec![false; old.len()];
            for slot in &slots {
                if let Slot::Keep(i) = slot {
                    prop_assert!(*i < old.len());
                    prop_assert!(!seen[*i]);
                    seen[*i] = true;
                }
            }
        }

        #[test]
        fn plan_of_the_same_keys_keeps_every_index(keys in keys()) {
            let slots = plan(&refs(&keys), &refs(&keys));
            prop_assert_eq!(slots.len(), keys.len());
            for (i, slot) in slots.iter().enumerate() {
                prop_assert_eq!(*slot, Slot::Keep(i));
            }
        }

        #[test]
        fn plan_reuses_a_unique_key_after_a_reorder(order in prop::collection::vec(0u8..6, 1..7)) {
            let mut unique = order.clone();
            unique.sort_unstable();
            unique.dedup();
            let old: Vec<Option<String>> = unique.iter().map(|n| Some(format!("k{n}"))).collect();
            let mut rotated = unique.clone();
            if !rotated.is_empty() {
                rotated.rotate_left(1);
            }
            let new: Vec<Option<String>> = rotated.iter().map(|n| Some(format!("k{n}"))).collect();
            let slots = plan(&refs(&old), &refs(&new));
            for (slot, key) in slots.iter().zip(&new) {
                match slot {
                    Slot::Keep(i) => prop_assert_eq!(old[*i].as_deref(), key.as_deref()),
                    Slot::Fresh => prop_assert!(false),
                }
            }
        }

        #[test]
        fn rove_stays_inside_the_group(here in 0i32..20, len in 1i32..20, step in prop_oneof![Just(i32::MIN), Just(i32::MAX), Just(-1), Just(1), -5i32..6]) {
            prop_assume!(here < len);
            let to = rove_to(here, len, step).unwrap();
            prop_assert!((0..len).contains(&to));
            if step == i32::MIN {
                prop_assert_eq!(to, 0);
            }
            if step == i32::MAX {
                prop_assert_eq!(to, len - 1);
            }
        }
    }

    #[test]
    fn duplicate_keys_reuse_the_last_old_node() {
        let old = [Some("a"), Some("b"), Some("a")];
        let new = [Some("a"), Some("b")];
        assert_eq!(plan(&old, &new), [Slot::Keep(2), Slot::Keep(1)]);
    }

    #[test]
    fn unkeyed_nodes_are_reused_in_order() {
        let old = [None, Some("a"), None];
        let new = [None, None, Some("a")];
        assert_eq!(plan(&old, &new), [Slot::Keep(0), Slot::Keep(2), Slot::Keep(1)]);
    }
}
