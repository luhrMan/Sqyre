use super::*;

#[test]
fn monitors_keep_the_kept_crates_slots_and_rects() {
    let slot = |index, x| sqyre_ports::MonitorSlot {
        index,
        rect: sqyre_ports::DesktopRect::new(x, 0, 1920, 1080),
    };
    let got = monitors(vec![slot(1, 0), slot(2, 1920), slot(0, 9)]);
    let want: Vec<(u32, DesktopRect)> = vec![
        (1, DesktopRect::new(0, 0, 1920, 1080)),
        (2, DesktopRect::new(1920, 0, 1920, 1080)),
    ];
    let got: Vec<(u32, DesktopRect)> = got.iter().map(|m| (m.slot.get(), m.rect)).collect();
    assert_eq!(got, want, "a slot 0 is not a monitor");
}
