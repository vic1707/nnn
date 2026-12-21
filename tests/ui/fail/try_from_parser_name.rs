use nnn::nnn;

fn _2(text: String) -> Result<u8, core::num::ParseIntError> {
    text.parse()
}

#[nnn(nnn_derive(TryFrom<String = _2>))]
struct Unnamed(u8);

fn main() {}
