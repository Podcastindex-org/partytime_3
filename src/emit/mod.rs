//! Turning parsed feeds into SQL statements, and the effects stream they produce.

pub mod batches;
pub mod effects;
pub mod mysql_sink;
pub mod sink;
pub mod sqlstring;
pub mod statements;
