use sqyre_next_domain::{EntityName, Macro};
use sqyre_next_executor::{run, RunKit};

fn start(kit: &RunKit, macro_: &Macro) {
    let _ = run(&EntityName::new("Farm"), macro_, kit);
}

fn main() {}
