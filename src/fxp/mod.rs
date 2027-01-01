//! fast-xml-parser 4.0.6 port: entity decoding, value conversion, validator, parser (tree driver), and
//! partytime2's validate-then-fix-up ladder.

mod doctype;
pub mod entities;
mod entities_data;
pub mod fixups;
pub mod ladder;
pub mod parser;
pub mod strnum;
pub mod validator;
pub mod value;
