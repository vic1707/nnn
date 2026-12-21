use nnn::nnn;

#[nnn(validators(not_empty => "empty", each(not_empty => "also empty")))]
struct Conflict(Vec<String>);

fn main() {}
