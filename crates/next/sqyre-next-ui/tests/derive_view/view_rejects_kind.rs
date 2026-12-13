use sqyre_next_ui::View;

#[derive(View)]
struct Bad {
    #[field(kind = Text)]
    name: String,
}

fn main() {}
