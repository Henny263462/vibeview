pub mod doc;
pub mod files;
pub mod ink;
pub mod letters;
pub mod model;
pub mod text;

pub fn fresh() -> String {
    ulid::Ulid::new().to_string()
}
