//! Encode/decode a small Wait+Loop+Press macro.
//!
//! Run: `cargo bench -p sqyre-next-serialize` or `make bench`.

use criterion::{criterion_group, criterion_main, Criterion};
use sqyre_next_domain::EntityName;
use sqyre_next_domain::Loop;
use sqyre_next_domain::Millis;
use sqyre_next_domain::{
    Action, ActionKind, Macro, MouseButton, Press, PressInput, PressState, ScalarValue,
};
use sqyre_next_serialize::{decode_macro_document, encode_macro_document};
use std::hint::black_box;
use std::time::Duration;

fn sample_macro() -> Macro {
    let mut m = Macro::new(0, vec![]);
    m.root = sqyre_next_domain::root_loop(vec![
        Action::new(ActionKind::timed_wait(Millis(ScalarValue::Int(25)))),
        Action::new(ActionKind::Loop(Loop {
            name: "inner".into(),
            count: Some(sqyre_next_domain::Count::Times(3)),
            condition: None,
            subactions: vec![Action::new(ActionKind::Press(Press::new(
                PressInput::Button(MouseButton::Left),
                PressState::Tap,
            )))],
        })),
    ]);
    m
}

fn bench_codec(c: &mut Criterion) {
    let macro_ = sample_macro();
    let name = EntityName::new("bench");
    let yaml = encode_macro_document(&name, &macro_).expect("encode");
    c.bench_function("encode_macro_wait_loop_press", |b| {
        b.iter(|| encode_macro_document(&name, black_box(&macro_)).unwrap());
    });
    c.bench_function("decode_macro_wait_loop_press", |b| {
        b.iter(|| decode_macro_document(black_box(&yaml)).unwrap());
    });
}

criterion_group! {
    name = benches;
    config = Criterion::default()
        .warm_up_time(Duration::from_millis(500))
        .measurement_time(Duration::from_secs(1));
    targets = bench_codec
}
criterion_main!(benches);
