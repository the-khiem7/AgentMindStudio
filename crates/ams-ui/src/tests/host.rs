//! The shell hooks of the window on the testing backend: the saved geometry is applied, a close
//! saves the geometry, and a second-start request brings the window to the front through the
//! shell's raise function. Mock time drives the poll timer; no window is shown on the screen.

use super::fake::Behavior;
use super::harness::{self as h, Config, Rig};
use crate::{Geometry, Host, Screen, install_host};
use slint::ComponentHandle;
use slint::platform::WindowEvent;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

#[test]
fn a_saved_geometry_is_restored_and_a_close_saves_it() {
    let r = Rig::open(Behavior::default(), &Config::default());
    let saved: Rc<RefCell<Vec<Geometry>>> = Rc::default();
    let s = Rc::clone(&saved);
    let host = Host {
        geometry: Some(Geometry {
            x: 40,
            y: 30,
            width: 1100,
            height: 700,
            maximized: false,
        }),
        screen: Some(Screen {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        }),
        save_geometry: Box::new(move |g| s.borrow_mut().push(g)),
        raise_requested: Box::new(|| false),
        raise: Box::new(|| {}),
    };
    let hosted = install_host(&r.ui, host);
    h::settle();
    let size = r.ui.window().size();
    assert_eq!((size.width, size.height), (1100, 700));
    r.ui.window().dispatch_event(WindowEvent::CloseRequested);
    h::settle();
    let got = saved.borrow().clone();
    assert_eq!(got.len(), 1, "one save on close");
    assert_eq!((got[0].width, got[0].height), (1100, 700));
    hosted.save_now(&r.ui);
    assert_eq!(saved.borrow().len(), 2, "the shutdown path saves again");
}

#[test]
fn an_unusable_saved_geometry_keeps_the_preferred_size() {
    let r = Rig::open(Behavior::default(), &Config::default());
    let host = Host {
        geometry: Some(Geometry {
            x: 0,
            y: 0,
            width: 50,
            height: 50,
            maximized: false,
        }),
        screen: Some(Screen {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        }),
        ..Host::none()
    };
    let _hosted = install_host(&r.ui, host);
    h::settle();
    let size = r.ui.window().size();
    assert_eq!(
        (size.width, size.height),
        (1280, 800),
        "the size of the test configuration stays"
    );
}

#[test]
fn a_second_start_request_raises_the_window_once_per_request() {
    let r = Rig::open(Behavior::default(), &Config::default());
    let pending = Rc::new(Cell::new(0u32));
    let raised = Rc::new(Cell::new(0u32));
    let (p, q) = (Rc::clone(&pending), Rc::clone(&raised));
    let host = Host {
        raise_requested: Box::new(move || {
            let n = p.get();
            p.set(0);
            n > 0
        }),
        raise: Box::new(move || q.set(q.get() + 1)),
        ..Host::none()
    };
    let _hosted = install_host(&r.ui, host);
    h::settle();
    assert_eq!(raised.get(), 0, "nothing asked yet");
    pending.set(2); // two starts arrived between two polls
    h::settle();
    assert_eq!(raised.get(), 1, "one raise for the requests of one poll");
    h::settle();
    assert_eq!(raised.get(), 1, "no request, no raise");
    pending.set(1);
    h::settle();
    assert_eq!(raised.get(), 2);
}
