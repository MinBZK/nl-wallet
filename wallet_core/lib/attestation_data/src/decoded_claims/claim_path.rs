//! JSON claims selection following [OpenID4VP §7.1.1].
//!
//! [OpenID4VP §7.1.1]: https://openid.net/specs/openid-4-verifiable-presentations-1_0.html#section-7.1.1

use attestation_types::claim_path::ClaimPath;
use utils::vec_at_least::VecNonEmpty;
use utils::vec_nonempty;

pub(crate) trait ClaimNode: Sized {
    /// A missing property drops this branch. Applying a key to a non-object invalidates the query.
    fn property(&self, key: &str) -> Result<Option<&Self>, ()>;
    fn elements(&self) -> Option<&[Self]>;
}

/// Resolve wildcards to concrete indices. A type error anywhere invalidates the entire selection.
pub(crate) fn select<'a, T: ClaimNode>(
    path: &VecNonEmpty<ClaimPath>,
    first_property: impl FnOnce(&str) -> Option<&'a T>,
) -> Vec<(VecNonEmpty<ClaimPath>, &'a T)> {
    let (first, remaining) = path.split_first();
    let Some(value) = first.try_key_path().and_then(first_property) else {
        return Vec::new();
    };
    let mut selected = vec![(vec_nonempty![first.clone()], value)];
    for step in remaining {
        let mut next = Vec::new();
        for (mut prefix, value) in selected {
            match step {
                ClaimPath::SelectByKey(key) => match value.property(key) {
                    Ok(Some(child)) => {
                        prefix.push(step.clone());
                        next.push((prefix, child));
                    }
                    Ok(None) => {}
                    Err(()) => return Vec::new(),
                },
                ClaimPath::SelectByInteger(index) => {
                    // A negative index is invalid in JSON claim paths.
                    let (Some(elements), Ok(index)) = (value.elements(), usize::try_from(*index)) else {
                        return Vec::new();
                    };
                    if let Some(child) = elements.get(index) {
                        prefix.push(step.clone());
                        next.push((prefix, child));
                    }
                }
                ClaimPath::SelectAll => {
                    let Some(elements) = value.elements() else {
                        return Vec::new();
                    };
                    next.extend((0..).zip(elements).map(|(index, child)| {
                        let mut path = prefix.clone();
                        path.push(ClaimPath::SelectByInteger(index));
                        (path, child)
                    }));
                }
            }
        }
        selected = next;
    }
    selected
}
