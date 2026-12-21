use nnn::nnn;

#[nnn(manual_error_display, validators(not_empty))]
struct Manual(String);

fn main() {}
