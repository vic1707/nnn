use nnn::nnn;

#[nnn(derive(serde::Deserialize<String, u8>))]
struct TwoSources(u8);

fn main() {}
