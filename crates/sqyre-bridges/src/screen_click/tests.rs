use super::*;

#[test]
fn a_point_or_color_pick_takes_one_click() {
    let pick = ScreenClick::new();
    pick.left_press_at(1, 1);
    assert_eq!(pick.take(), None, "nothing armed");
    pick.arm(ClickTarget::Point);
    assert!(pick.is_armed() && pick.wants_moves());
    pick.pointer_at(10, 20);
    assert_eq!(
        pick.draft(),
        Some(ScreenClickDraft {
            target: ClickTarget::Point,
            pointer: (10, 20),
            first: None
        })
    );
    pick.left_press();
    assert_eq!(pick.take(), Some(Picked::Point { x: 10, y: 20 }));
    assert_eq!(pick.take(), None);
    assert!(!pick.wants_moves());

    pick.arm(ClickTarget::Color);
    pick.left_press_at(3, 4);
    assert_eq!(pick.take(), Some(Picked::Color { x: 3, y: 4 }));
}

#[test]
fn an_area_takes_two_clicks_or_a_held_drag() {
    let pick = ScreenClick::with_drag_hold(Duration::from_secs(3600));
    pick.arm(ClickTarget::Area);
    pick.left_press_at(50, 60);
    pick.pointer_at(10, 20);
    let draft = pick.draft().expect("draft");
    assert_eq!(
        draft.area(),
        Some(DesktopRect::from_corners(50, 60, 10, 20))
    );
    pick.left_release_at(10, 20);
    assert!(pick.is_armed(), "a quick release does not finish it");
    pick.left_press_at(10, 20);
    assert_eq!(
        pick.take(),
        Some(Picked::Area {
            press: (50, 60),
            rect: DesktopRect::from_corners(50, 60, 10, 20)
        })
    );

    let drag = ScreenClick::with_drag_hold(Duration::ZERO);
    drag.arm(ClickTarget::Area);
    assert_eq!(drag.draft().and_then(|d| d.area()), None);
    drag.left_press_at(1, 2);
    drag.left_release_at(30, 40);
    assert_eq!(
        drag.take(),
        Some(Picked::Area {
            press: (1, 2),
            rect: DesktopRect::from_corners(1, 2, 30, 40)
        })
    );
    drag.left_release_at(1, 1);
}

/// Each press and release of a cells pick is one drag, however short, and
/// the pick stays open for the next until Esc; none is lost while the UI
/// is behind.
#[test]
fn a_cells_pick_takes_drags_until_esc() {
    let pick = ScreenClick::with_drag_hold(Duration::from_secs(3600));
    pick.arm(ClickTarget::Cells);
    pick.left_release_at(1, 1);
    assert_eq!(pick.take(), None, "a release alone is no drag");
    pick.left_press_at(5, 6);
    pick.pointer_at(30, 40);
    let draft = pick.draft().expect("draft");
    assert_eq!((draft.first, draft.area()), (Some((5, 6)), None));
    pick.left_release_at(30, 40);
    assert!(pick.is_armed(), "a drag does not finish it");
    pick.left_press_at(7, 8);
    pick.left_release_at(7, 8);
    assert!(pick.on_escape());
    assert!(!pick.is_armed());
    let taken: Vec<Picked> = std::iter::from_fn(|| pick.take()).collect();
    assert_eq!(
        taken,
        [
            Picked::Cells {
                press: (5, 6),
                release: (30, 40)
            },
            Picked::Cells {
                press: (7, 8),
                release: (7, 8)
            },
            Picked::Cancelled,
        ]
    );
}

#[test]
fn a_hook_click_lands_at_the_pointer_source() {
    let pick = ScreenClick::with_drag_hold(Duration::ZERO);
    pick.set_pointer_source(Some(Arc::new(|| Some((7, 8)))));
    pick.arm(ClickTarget::Area);
    pick.pointer_at(1, 1);
    pick.left_press();
    pick.left_release();
    assert!(matches!(
        pick.take(),
        Some(Picked::Area { press: (7, 8), .. })
    ));
    pick.set_pointer_source(None);
    pick.arm(ClickTarget::Point);
    pick.pointer_at(2, 3);
    pick.left_press();
    assert_eq!(pick.take(), Some(Picked::Point { x: 2, y: 3 }));
}

#[test]
fn esc_cancels_an_open_pick_and_a_grab_owns_the_input() {
    let pick = ScreenClick::new();
    assert!(!pick.on_escape());
    pick.arm(ClickTarget::Point);
    pick.set_grab_owns_input(true);
    assert!(pick.grab_owns_input() && pick.block_hook_clicks());
    pick.allow_hook_clicks();
    assert!(pick.grab_owns_input() && !pick.block_hook_clicks());
    assert!(format!("{pick:?}").contains("Point"));
    assert!(pick.on_escape());
    assert_eq!(pick.take(), Some(Picked::Cancelled));
    pick.arm(ClickTarget::Point);
    assert!(
        !pick.grab_owns_input(),
        "a new pick starts without the grab"
    );
    pick.disarm();
    assert!(!pick.is_armed() && pick.draft().is_none());
}
