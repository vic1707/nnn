use nnn::nnn;

#[nnn(validators(not_empty => "empty: {0}"))]
struct NoField(String);

fn main() {}
