use super::*;

#[test]
fn an_image_is_exactly_its_pixels() {
    let img = ImageBuf::new(2, 1, vec![1, 2, 3, 4, 5, 6]).expect("2x1");
    assert_eq!((img.width(), img.height()), (2, 1));
    assert_eq!(img.pixel(1, 0), Some([4, 5, 6]));
    assert_eq!(img.pixel(2, 0), None);
    assert_eq!(img.pixel(0, 1), None);
    assert_eq!(
        ImageBuf::new(2, 2, vec![0; 6]),
        Err(ImageSizeError {
            width: 2,
            height: 2,
            len: 6
        })
    );
    assert_eq!(
        ImageBuf::new(2, 2, vec![0; 6]).unwrap_err().to_string(),
        "6 bytes are not a 2x2 RGB image"
    );
    assert!(ImageBuf::new(0, 0, Vec::new()).is_ok());
}

#[test]
fn a_frame_token_is_its_value() {
    assert_eq!(FrameToken::new(7).get(), 7);
    assert_ne!(FrameToken::new(7), FrameToken::new(8));
}

#[test]
fn a_crop_keeps_the_pixels_inside_the_image() {
    let rgb: Vec<u8> = (0..3 * 3 * 3).map(|v| v as u8).collect();
    let img = ImageBuf::new(3, 3, rgb).expect("3x3");
    let mid = img.crop(DesktopRect::new(1, 1, 1, 1)).expect("inside");
    assert_eq!((mid.width(), mid.height()), (1, 1));
    assert_eq!(mid.pixel(0, 0), img.pixel(1, 1));
    let corner = img.crop(DesktopRect::new(2, -1, 5, 2)).expect("clipped");
    assert_eq!((corner.width(), corner.height()), (1, 1));
    assert_eq!(corner.pixel(0, 0), img.pixel(2, 0));
    assert_eq!(img.crop(DesktopRect::new(3, 0, 1, 1)), None);
    assert_eq!(img.crop(DesktopRect::new(0, 0, 0, 1)), None);
}

#[test]
fn an_image_is_filled_everywhere_but_inside_the_kept_rects() {
    let img = ImageBuf::new(3, 2, (1..=18).collect::<Vec<u8>>()).expect("3x2");
    let kept = [
        DesktopRect::new(-1, -1, 2, 2),
        DesktopRect::new(2, 1, 9, 9),
        DesktopRect::new(7, 0, 1, 1),
    ];
    let only = img.only(&kept, [0, 0, 0]);
    for (x, y) in [(0, 0), (1, 0), (2, 0), (0, 1), (1, 1), (2, 1)] {
        let is_kept = [(0, 0), (2, 1)].contains(&(x, y));
        let expected = if is_kept {
            img.pixel(x, y)
        } else {
            Some([0, 0, 0])
        };
        assert_eq!(only.pixel(x, y), expected, "{x}, {y}");
    }
}
