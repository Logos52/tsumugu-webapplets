use ts_core::prelude::*;

fn rank(r: Role) -> Option<u8> {
    Some(match r {
        Role::Subject | Role::Time => 0,
        Role::Place => 1,
        Role::Manner => 2,
        Role::Verb => 3,
        Role::Object | Role::Complement => 4,

        _ => return None,
    })
}

pub fn misplaced(roles: &[Role]) -> Option<(usize, String)> {
    let mut last: Option<(u8, Role)> = None;
    for (i, r) in roles.iter().enumerate() {
        let Some(k) = rank(*r) else { continue };
        match last {
            Some((before, other)) if k < before => {
                return Some((i, format!("The {} goes before the {}.", r.label(), other.label())));
            }
            _ => last = Some((k, *r)),
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use Role::*;

    #[test]
    fn the_rule() {
        assert_eq!(misplaced(&[Subject, Time, Place, Manner, Verb, Object]), None);
        assert_eq!(misplaced(&[Time, Subject, Verb]), None);
        assert_eq!(misplaced(&[Subject, Verb, Object, Time]), Some((3, "The time goes before the object.".into())));
        assert_eq!(misplaced(&[Subject, Verb, Particle, Place]).map(|m| m.0), Some(3));
        assert_eq!(misplaced(&[Subject, Place, Time, Verb]), Some((2, "The time goes before the place.".into())));
        assert_eq!(misplaced(&[Subject, Adverb, Verb, Complement]), None);
    }
}
