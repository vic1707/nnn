use nnn::nnn;

#[nnn(validators(not_empty => "a" => "b"))]
struct Twice(String);

fn main() {}
