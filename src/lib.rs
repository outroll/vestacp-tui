//! `VestaCP` Lite - A TUI application for managing properties running in Incus.

pub mod incus;
pub mod models;
pub mod ui;
pub mod util;

/// Similar to the `std::dbg!` macro, but generates `tracing` events rather
/// than printing to standard output.
///
/// By default, the verbosity level for the generated events is `DEBUG`, but
/// this can be customized.
#[macro_export]
macro_rules! dbg {
     (target: $target:expr, level: $level:expr, $ex:expr) => {
         match $ex {
             value => {
                 tracing::event!(target: $target, $level, ?value, stringify!($ex));
                 value
             }
         }
     };
     (level: $level:expr, $ex:expr) => {
         dbg!(target: module_path!(), level: $level, $ex)
     };
     (target: $target:expr, $ex:expr) => {
         dbg!(target: $target, level: tracing::Level::DEBUG, $ex)
     };
     ($ex:expr) => {
         dbg!(level: tracing::Level::DEBUG, $ex)
     };
 }
