//! Bluetooth from the real keys against a fake BlueZ: a scan finds a
//! speaker, Enter pairs it with the adapter pairable for that pairing
//! only, trusts and connects it, and Forget held on Del drops a device.

use gh0st_app::testing::Driver;
use gh0st_settings::app::Settings;

mod common;
use common::fakebluez::{self, ADAPTER, Dev};

#[test]
fn scan_pair_and_forget() {
    common::stub_tools();
    let mut buds = Dev::new("AA:BB:CC:DD:EE:01", "Buds");
    buds.paired = true;
    let mut jbl = Dev::new("D8:37:3B:35:E0:81", "JBL Xtreme 3");
    jbl.hidden = true;
    let (buds_path, jbl_path) = (buds.path.clone(), jbl.path.clone());
    let (conn, bluez) = fakebluez::start(true, vec![buds, jbl]);

    let mut d = Driver::new(Settings::new().with_bluez(conn));
    d.jobs(2000).pump(200);
    d.keys("x\nx\nx\nenter").pump(200);
    assert_eq!(d.title(), "Bluetooth");

    // Scan, for its time, then stop.
    d.keys("u").pump(200);
    assert!(bluez.called(&format!("StartDiscovery {ADAPTER}")));
    d.wait(20_100).pump(200);
    assert!(bluez.called(&format!("StopDiscovery {ADAPTER}")));

    // The switch, Buds (paired), then JBL (found).
    d.keys("x\nx\nenter").pump(300);
    let calls = bluez.calls();
    let order = [
        format!("Set {ADAPTER} PairableTimeout=180"),
        format!("Set {ADAPTER} Pairable=true"),
        format!("Pair {jbl_path}"),
        format!("Set {ADAPTER} Pairable=false"),
        format!("Connect {jbl_path}"),
        format!("Set {jbl_path} Trusted=true"),
    ];
    let at: Vec<usize> = order
        .iter()
        .map(|c| calls.iter().position(|x| x == c).expect(c))
        .collect();
    assert!(at.windows(2).all(|w| w[0] < w[1]), "{calls:?}");
    assert_eq!(d.toast(), Some("Paired with JBL Xtreme 3"));

    // JBL, connected, is first now: the third row is Buds. A tap asks for
    // a hold; the hold forgets.
    d.keys("backspace").pump(200);
    assert_eq!(d.toast(), Some("Hold to forget"));
    assert!(!bluez.called(&format!("RemoveDevice {buds_path}")));
    d.keys("down backspace")
        .wait(1000)
        .keys("up backspace")
        .pump(300);
    assert!(bluez.called(&format!("RemoveDevice {buds_path}")));
    assert_eq!(d.toast(), Some("Forgot Buds"));
}

#[test]
fn a_refusal_says_so() {
    common::stub_tools();
    let mut jbl = Dev::new("D8:37:3B:35:E0:81", "JBL Xtreme 3");
    jbl.hidden = true;
    jbl.refuse = Some("org.bluez.Error.AuthenticationRejected");
    let (conn, bluez) = fakebluez::start(true, vec![jbl]);
    let mut d = Driver::new(Settings::new().with_bluez(conn));
    d.jobs(2000).pump(200);
    d.keys("x\nx\nx\nenter").pump(200);
    d.keys("u").pump(200);
    d.wait(20_100).pump(200);
    d.keys("x\nenter").pump(300);
    assert_eq!(d.toast(), Some("JBL Xtreme 3 refused to pair"));
    assert!(bluez.called(&format!("Set {ADAPTER} Pairable=false")));
}

#[test]
fn a_nameless_gamepad_pairs_by_connecting() {
    common::stub_tools();
    let mut pad = Dev::new("AA:BB:CC:DD:EE:02", "");
    pad.icon = "input-gaming".into();
    pad.hidden = true;
    // BlueZ says Pair is unsupported for it: Connect does the bond.
    pad.refuse = Some("org.bluez.Error.NotSupported");
    let path = pad.path.clone();
    let (conn, bluez) = fakebluez::start(true, vec![pad]);
    let mut d = Driver::new(Settings::new().with_bluez(conn));
    d.jobs(2000).pump(200);
    d.keys("x\nx\nx\nenter").pump(200);
    d.keys("u").pump(200);
    d.wait(20_100).pump(200);
    // Row 1 is the gamepad, after the switch: the list keeps it even
    // though its name is empty.
    d.keys("x\nenter").pump(400);
    assert!(bluez.called(&format!("Pair {path}")));
    assert!(bluez.called(&format!("Connect {path}")));
    assert_eq!(d.toast(), Some("Paired with Gamepad EE:02"));
}

#[test]
fn a_refused_scan_ends_the_pairing_that_waited() {
    common::stub_tools();
    let mut pad = Dev::new("AA:BB:CC:DD:EE:03", "");
    pad.icon = "input-gaming".into();
    pad.hidden = true;
    let (conn, bluez) = fakebluez::start(true, vec![pad]);
    let mut d = Driver::new(Settings::new().with_bluez(conn));
    d.jobs(2000).pump(200);
    d.keys("x\nx\nx\nenter").pump(200);
    // A scan finds the pad; stopping it drops it, as BlueZ does with what
    // it never paired. The page keeps the row for an input device.
    d.keys("u").pump(200).wait(20_100).pump(200);
    // Pairing looks for it again, and a discovery the kernel still thinks
    // runs says Busy.
    bluez.refuse_scan(Some("org.bluez.Error.InProgress"));
    d.keys("x\nenter").pump(400);
    assert_eq!(d.toast(), Some("Bluetooth is busy. Turn it off and on"));
    // The pairing ended with the scan. Enter starts a new one, instead of
    // "One moment" for good.
    let start = format!("StartDiscovery {ADAPTER}");
    let before = bluez.calls().iter().filter(|c| *c == &start).count();
    d.keys("enter").pump(400);
    let after = bluez.calls().iter().filter(|c| *c == &start).count();
    assert_eq!(after, before + 1, "{:?}", bluez.calls());
}

#[test]
fn a_refused_gamepad_pair_is_not_trusted() {
    common::stub_tools();
    let mut pad = Dev::new("AA:BB:CC:DD:EE:04", "");
    pad.icon = "input-gaming".into();
    pad.hidden = true;
    // Pair is this pad's method, and it failed at authentication: another
    // way in is not the answer, and it is not trusted either.
    pad.refuse = Some("org.bluez.Error.AuthenticationFailed");
    let path = pad.path.clone();
    let (conn, bluez) = fakebluez::start(true, vec![pad]);
    let mut d = Driver::new(Settings::new().with_bluez(conn));
    d.jobs(2000).pump(200);
    d.keys("x\nx\nx\nenter").pump(200);
    d.keys("u").pump(200).wait(20_100).pump(200);
    d.keys("x\nenter").pump(400);
    assert_eq!(d.toast(), Some("Gamepad EE:04 refused to pair"));
    assert!(!bluez.called(&format!("Set {path} Trusted=true")));
    assert!(!bluez.called(&format!("Connect {path}")));
}

#[test]
fn a_second_scan_still_lists_what_bluez_saw_lately() {
    common::stub_tools();
    let mut jbl = Dev::new("D8:37:3B:35:E0:81", "JBL Xtreme 3");
    jbl.hidden = true;
    let jbl_path = jbl.path.clone();
    let (conn, bluez) = fakebluez::start(true, vec![jbl]);
    let mut d = Driver::new(Settings::new().with_bluez(conn));
    d.jobs(2000).pump(200);
    d.keys("x\nx\nx\nenter").pump(200);
    // The first scan finds it; the second hears nothing new of it.
    d.keys("u").pump(200).wait(20_100).pump(200);
    d.keys("u").pump(200).wait(20_100).pump(200);
    assert_ne!(d.toast(), Some("Nothing found. Is it in pairing mode?"));
    d.keys("x\nenter").pump(300);
    assert!(bluez.called(&format!("Pair {jbl_path}")));
}
