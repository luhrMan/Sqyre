use sqyre_ui::{ShowCx, View};

struct LeafView;

impl View for LeafView {
    fn show(&mut self, _cx: &mut ShowCx<'_>) {}
}

/// The right panel's view must say what its strip shows.
#[derive(View)]
struct Page {
    #[field(place = Right)]
    form: LeafView,
}

fn main() {}
