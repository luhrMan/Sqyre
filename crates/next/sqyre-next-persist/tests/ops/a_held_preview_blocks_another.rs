use sqyre_next_persist::{LiveHolders, Op, Writer};

fn twice(writer: &mut Writer, live: &LiveHolders<'_>, a: Vec<Op>, b: Vec<Op>) {
    let first = writer.preview(a, live).unwrap();
    let second = writer.preview(b, live).unwrap();
    drop(second);
    drop(first);
}

fn main() {}
