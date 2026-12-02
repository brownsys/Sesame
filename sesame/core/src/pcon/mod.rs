#[cfg(not(feature = "no_obfuscated_pointer"))]
mod obfuscated_pointer;
#[cfg(feature = "no_obfuscated_pointer")]
mod no_obfuscated_pointer;
mod pcon_type;

pub use pcon_type::*;

// What a PCon stores its data in: behind an obfuscated heap pointer by
// default, or inline under the `no_obfuscated_pointer` feature.
#[cfg(not(feature = "no_obfuscated_pointer"))]
pub(crate) type PConStorage<T> = obfuscated_pointer::ObPtr<T>;
#[cfg(feature = "no_obfuscated_pointer")]
pub(crate) type PConStorage<T> = no_obfuscated_pointer::Inline<T>;
