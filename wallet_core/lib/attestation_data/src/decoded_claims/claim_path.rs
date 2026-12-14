use attestation_types::claim_path::ArrayIndex;
use attestation_types::claim_path::SdJwtClaimsPathPointer;
use attestation_types::claim_path::SdJwtPathComponent;
use utils::vec_at_least::IntoNonEmptyIterator;
use utils::vec_at_least::NonEmptyIterator;
use utils::vec_at_least::VecNonEmpty;
use utils::vec_nonempty;

/// Why a claims path pointer selects nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum SelectionError {
    #[error("no claims found at claims path pointer")]
    Missing,

    #[error("claims path pointer component does not match the type of the claim")]
    TypeMismatch,
}

/// A step of a claims path pointer was applied to a node of the wrong type.
#[derive(Debug)]
pub(crate) struct TypeMismatch;

/// A node of decoded claims that a claims path pointer can step into.
pub(crate) trait ClaimNode: Sized {
    /// A key to look up in a map.
    type Key<'k>: Copy;

    /// Look up a key in a map: `None` if it is missing, [`TypeMismatch`] if this is not a map.
    fn entry(&self, key: Self::Key<'_>) -> Result<Option<&Self>, TypeMismatch>;

    /// The elements of an array, or [`TypeMismatch`] if this is not an array.
    fn elements(&self) -> Result<&[Self], TypeMismatch>;
}

/// One step of a claims path pointer, after its component has been interpreted for the format.
#[derive(Clone, Copy)]
pub(crate) enum Step<K> {
    Key(K),
    Index(ArrayIndex),
    All,
}

/// The selected nodes, each with the concrete path components that lead to it.
pub(crate) type Selection<'a, C, T> = VecNonEmpty<(Vec<C>, &'a T)>;

/// Apply one step to every selected node. Missing keys or indices drop only the affected nodes.
///
/// The concrete path of each node is extended with `component`, or for [`Step::All`] with `index_component` of the
/// index of each element.
pub(crate) fn select_step<'a, C: Clone, T: ClaimNode>(
    selected: Selection<'a, C, T>,
    step: Step<T::Key<'_>>,
    component: &C,
    index_component: impl Fn(ArrayIndex) -> C,
) -> Result<Selection<'a, C, T>, SelectionError> {
    let mut next = Vec::new();
    for (mut prefix, node) in selected {
        match step {
            Step::Key(key) => {
                let child = node.entry(key).map_err(|_| SelectionError::TypeMismatch)?;
                if let Some(child) = child {
                    prefix.push(component.clone());
                    next.push((prefix, child));
                }
            }
            Step::Index(index) => {
                let elements = node.elements().map_err(|_| SelectionError::TypeMismatch)?;
                if let Some(child) = index.get(elements) {
                    prefix.push(component.clone());
                    next.push((prefix, child));
                }
            }
            Step::All => {
                let elements = node.elements().map_err(|_| SelectionError::TypeMismatch)?;
                next.extend(ArrayIndex::enumerate(elements).map(|(index, child)| {
                    let mut path = prefix.clone();
                    path.push(index_component(index));
                    (path, child)
                }));
            }
        }
    }

    VecNonEmpty::try_from(next).map_err(|_| SelectionError::Missing)
}

/// Resolve a typed claims path against a JSON-shaped value, keeping the concrete indices of wildcard matches.
pub(crate) fn select<'a, T: for<'k> ClaimNode<Key<'k> = &'k str>>(
    path: &SdJwtClaimsPathPointer,
    first: Option<&'a T>,
) -> Result<VecNonEmpty<(SdJwtClaimsPathPointer, &'a T)>, SelectionError> {
    let first = first.ok_or(SelectionError::Missing)?;

    let selected = path
        .components()
        .iter()
        .try_fold(vec_nonempty![(Vec::new(), first)], |selected, component| {
            let step = match component {
                SdJwtPathComponent::Key(key) => Step::Key(key.as_str()),
                SdJwtPathComponent::Index(index) => Step::Index(*index),
                SdJwtPathComponent::All => Step::All,
            };
            select_step(selected, step, component, SdJwtPathComponent::Index)
        })?;

    let selected = selected
        .into_nonempty_iter()
        .map(|(components, node)| (SdJwtClaimsPathPointer::new(path.claim().clone(), components), node))
        .collect();

    Ok(selected)
}
