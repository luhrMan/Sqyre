use sqyre_next_domain::Fields;

mod as_is {
    pub fn serialize<S: serde::Serializer>(v: &String, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(v)
    }
}

#[derive(Debug, Fields, serde::Serialize)]
struct Store {
    /// Where the value goes.
    #[serde(flatten, with = "as_is")]
    target: String,
}

impl sqyre_next_domain::Unused for Store {}

fn main() {
    let _ = <Store as Fields>::FIELDS;
}
