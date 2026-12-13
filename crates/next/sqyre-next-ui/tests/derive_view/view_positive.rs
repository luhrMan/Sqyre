use sqyre_next_ui::{ShowCx, View};

struct LeafView;

impl View for LeafView {
    fn show(&mut self, _cx: &mut ShowCx<'_>) {}
}

#[derive(View)]
struct Toolbar {
    run: LeafView,
}

#[derive(View)]
struct Root {
    #[field(place = Toolbar)]
    toolbar: Toolbar,
    status: LeafView,
}

#[derive(View)]
enum Page {
    Macros(Toolbar),
    Empty,
}

fn main() {}
