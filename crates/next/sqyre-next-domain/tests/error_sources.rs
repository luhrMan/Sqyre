//! A domain error keeps its cause: walking `source()` reaches it.

use std::error::Error;

use sqyre_next_domain::{
    assemble_atlas_nodes, AtlasTarget, Count, CountError, EntityName, VariableStore,
};

/// Each error in `error`'s chain, outermost first, by its message.
fn chain(error: &(dyn Error + 'static)) -> Vec<String> {
    std::iter::successors(Some(error), |&e| e.source())
        .map(ToString::to_string)
        .collect()
}

#[test]
fn an_atlas_fault_keeps_the_count_error_that_caused_it() {
    let cause = Count::parse("{n} +")
        .evaluate(&VariableStore::new())
        .unwrap_err();
    assert!(matches!(cause, CountError::Resolve(_)), "{cause:?}");
    let members = [AtlasTarget::SearchArea(EntityName::new("Grid"))];
    let (nodes, faults) =
        assemble_atlas_nodes(&members, |_| Err(cause.clone()), |_| Ok((0, 0, 1, 1)));
    assert!(nodes.is_empty());
    assert_eq!(
        chain(&faults[0]),
        [
            format!("lookup search area Grid: {cause}"),
            cause.to_string()
        ]
    );
}
