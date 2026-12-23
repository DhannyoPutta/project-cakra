//! What `cakrawala check` prints.

use std::path::Path;
use std::process::Command;

mod common;

use common::PROGRAM;

/// What goes to standard output and to standard error.
fn check(folder: &Path) -> (String, String) {
    let ended = Command::new(PROGRAM)
        .arg("check")
        .arg(folder)
        .output()
        .expect("start");
    assert!(ended.status.success(), "{ended:?}");
    let text = |bytes| String::from_utf8(bytes).expect("text");
    (text(ended.stdout), text(ended.stderr))
}

#[test]
fn a_step_says_where_it_runs() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/taxi");
    let (printed, warned) = check(&folder);
    assert_eq!(
        printed,
        "taxi: 4 nodes, longest chain 3\n\
         \n\
         \x20 trips       data    data/trips.csv\n\
         \x20 long_trips  sql     nodes/long_trips.sql  <- trips  (runs inside by_zone)\n\
         \x20 zones       data    data/zones.csv\n\
         \x20 by_zone     sql     nodes/by_zone.sql  <- long_trips, zones\n"
    );
    assert_eq!(warned, "");
}
