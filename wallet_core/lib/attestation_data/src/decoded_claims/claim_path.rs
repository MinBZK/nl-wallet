use attestation_types::claim_path::ArrayIndex;
use attestation_types::claim_path::SdJwtClaimsPathPointer;
use attestation_types::claim_path::SdJwtPathComponent;

pub(crate) trait ClaimNode: Sized {
    /// A missing key drops this branch. A key on a non-object invalidates the whole selection.
    fn property(&self, key: &str) -> Result<Option<&Self>, ()>;
    fn elements(&self) -> Option<&[Self]>;
}

/// Resolve a typed claims path against a JSON-shaped value, keeping the concrete indices of wildcard matches.
pub(crate) fn select<'a, T: ClaimNode>(
    path: &SdJwtClaimsPathPointer,
    first: Option<&'a T>,
) -> Vec<(SdJwtClaimsPathPointer, &'a T)> {
    let Some(value) = first else {
        return Vec::new();
    };

    let mut selected = vec![(SdJwtClaimsPathPointer::new(path.claim().clone(), Vec::new()), value)];
    for component in path.components() {
        let mut next = Vec::new();
        for (mut prefix, value) in selected {
            match component {
                SdJwtPathComponent::Key(key) => {
                    let Ok(child) = value.property(key.as_str()) else {
                        return Vec::new();
                    };
                    if let Some(child) = child {
                        prefix.push(component.clone());
                        next.push((prefix, child));
                    }
                }
                SdJwtPathComponent::Index(index) => {
                    let Some(array) = value.elements() else {
                        return Vec::new();
                    };
                    if let Some(child) = index.get(array) {
                        prefix.push(component.clone());
                        next.push((prefix, child));
                    }
                }
                SdJwtPathComponent::All => {
                    let Some(array) = value.elements() else {
                        return Vec::new();
                    };
                    next.extend(ArrayIndex::enumerate(array).map(|(index, child)| {
                        let mut path = prefix.clone();
                        path.push(SdJwtPathComponent::Index(index));
                        (path, child)
                    }));
                }
            }
        }
        selected = next;
    }
    selected
}
