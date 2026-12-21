use nnn::nnn;

#[nnn(cfg(test, manual_error_display), validators(not_empty))]
struct Manual(String);

fn main() {}
