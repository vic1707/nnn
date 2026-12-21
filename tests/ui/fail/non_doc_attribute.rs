use nnn::nnn;

/// Doc comments are fine.
#[nnn(validators(not_empty))]
#[allow(dead_code)]
struct NotDoc(String);

fn main() {}
