use sqyre_next_persist::{Draft, Op, VariantImage};

fn save(draft: Draft<VariantImage>) -> Op {
    Op::update(draft)
}

fn main() {}
