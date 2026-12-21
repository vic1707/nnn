//! Doc comments on the type are kept, whether above or below `#[nnn]`.
use nnn::nnn;

/// Above the macro.
#[nnn(validators(not_empty))]
struct Above(String);

#[nnn(validators(not_empty))]
/// Below the macro.
#[doc = "As an attribute too."]
struct Below(String);

fn main() {}
