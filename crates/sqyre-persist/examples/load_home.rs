fn main() {
    match sqyre_persist::Library::load_default() {
        Ok(library) => {
            println!("ok macros={}", library.macros().len());
            for m in library.macros() {
                let mut n = 0usize;
                m.root.walk(&mut |_| n += 1);
                println!("  {}: nodes={n}", m.name);
            }
        }
        Err(e) => {
            eprintln!("fail: {e}");
            std::process::exit(1);
        }
    }
}
