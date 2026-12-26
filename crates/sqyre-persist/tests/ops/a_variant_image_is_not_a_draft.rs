use sqyre_persist::{Draft, Op, PngImage};

fn save(draft: Draft<PngImage>) -> Op {
    Op::update(draft)
}

fn main() {}
