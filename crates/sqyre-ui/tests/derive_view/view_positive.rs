use sqyre_ui::{ActionIconSpec, ShowCx, SideView, Strip, StripPicture, View};

struct LeafView;

impl View for LeafView {
    fn show(&mut self, _cx: &mut ShowCx<'_>) {}
}

impl SideView for LeafView {
    fn strip(&self) -> Strip {
        Strip {
            picture: StripPicture::Icon(ActionIconSpec::PanelLeft),
            mark: None,
        }
    }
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

/// Any declaration order compiles; the derive shows placed fields
/// in panel-safe order (centre last) at runtime.
#[derive(View)]
struct OutOfOrder {
    #[field(place = Center)]
    center: LeafView,
    #[field(place = Right)]
    form: LeafView,
    #[field(place = Left)]
    list: LeafView,
    #[field(place = Toolbar)]
    toolbar: LeafView,
    #[field(place = Window)]
    deep: LeafView,
}

#[derive(View)]
enum Page {
    Macros(Toolbar),
    Empty,
}

fn main() {}
