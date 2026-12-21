use nnn::nnn;

#[nnn(nnn_derive(TryFrom<String = |s: String| s.parse::<u8>()>))]
struct Closure(u8);

fn main() {}
