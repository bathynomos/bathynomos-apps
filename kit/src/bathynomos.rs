//! What BathynomOS does for the applications that it runs. Nothing else asks
//! whether it is there.

use std::env;

/// The socket on which it tells them things.
const SOCKET: &str = "BATHYNOMOS_APP";
/// Where it shows the drives plugged into the console.
pub const DRIVES: &str = "/run/bathynomos/drives";

/// Whether the history of what is used may be kept: the profile of the console can
/// say no.
pub fn allows_history() -> bool {
    env::var_os("BATHYNOMOS_HISTORY").is_none_or(|value| value != "off")
}

/// Whether it runs this application.
pub fn is_there() -> bool {
    env::var_os(SOCKET).is_some()
}

/// Whether the button that confirms is always the bottom one for the
/// application: the console swaps it with the right one itself, on the
/// controllers that want it.
pub fn swaps_confirm() -> bool {
    is_there()
}
