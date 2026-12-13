use sqyre_next_ui::View;

struct LeafView;

impl View for LeafView {
    fn show(&mut self, _cx: &mut sqyre_next_ui::ShowCx<'_>) {}
}

#[derive(View)]
struct Bad {
    #[field(place = Centre)]
    center: LeafView,
}

fn main() {}
