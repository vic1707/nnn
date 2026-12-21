use nnn::nnn;

#[nnn(validators(not_empty => 3))]
struct NotAString(String);

fn main() {}
