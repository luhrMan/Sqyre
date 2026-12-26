use super::*;

#[test]
fn the_last_publish_is_the_snapshot() {
    let vars = SharedRuntimeVars::new();
    let gold = (EntityName::new("Gold"), "12".to_string());
    vars.publish(&[gold.clone(), (EntityName::new("Bag"), "3".into())]);
    vars.publish(std::slice::from_ref(&gold));
    assert_eq!(vars.snapshot(), [gold]);
    vars.clear();
    assert!(vars.snapshot().is_empty());
}
