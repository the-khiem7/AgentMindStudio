//! Usage: uia-probe <process-id>. Finds the top-level window of the process, reports the LiveSetting of
//! the status text, subscribes to LiveRegionChanged, invokes the "Change status" button twice, and prints
//! every event received.
#![allow(clippy::print_stdout)]

use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};
use windows::Win32::System::Com::*;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::System::Variant::VARIANT;
use windows::core::*;

fn bs(b: &BSTR) -> String {
    String::from_utf16_lossy(b)
}

static EVENTS: AtomicU32 = AtomicU32::new(0);

#[implement(IUIAutomationEventHandler)]
struct Handler;

impl IUIAutomationEventHandler_Impl for Handler_Impl {
    fn HandleAutomationEvent(&self, sender: Ref<'_, IUIAutomationElement>, eventid: UIA_EVENT_ID) -> Result<()> {
        let name = sender.as_ref().and_then(|s| unsafe { s.CurrentName().ok() }).map(|b| bs(&b)).unwrap_or_default();
        println!("event id={} sender name='{}'", eventid.0, name);
        EVENTS.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
}

fn main() -> Result<()> {
    let pid: i32 = std::env::args().nth(1).and_then(|s| s.parse().ok()).expect("pid");
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let ui: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
        let root = ui.GetRootElement()?;
        let cond = ui.CreatePropertyCondition(UIA_ProcessIdPropertyId, &VARIANT::from(pid))?;
        let win = root.FindFirst(TreeScope_Children, &cond)?;
        println!("window: '{}'", bs(&win.CurrentName()?));
        // status text: the Text whose name starts with "heading result" or "status update"
        let all = win.FindAll(TreeScope_Descendants, &ui.CreateTrueCondition()?)?;
        let mut status = None;
        for i in 0..all.Length()? {
            let e = all.GetElement(i)?;
            let n = bs(&e.CurrentName()?);
            if n.starts_with("heading result") || n.starts_with("status update") {
                status = Some(e);
            }
        }
        let status = status.expect("status text element");
        let live = status.GetCurrentPropertyValue(UIA_LiveSettingPropertyId)?;
        println!("LiveSetting property of the status text: {:?} (0=Off,1=Polite,2=Assertive)", i32::try_from(&live).ok());
        let handler: IUIAutomationEventHandler = Handler.into();
        ui.AddAutomationEventHandler(UIA_LiveRegionChangedEventId, &win, TreeScope_Subtree, None, &handler)?;
        let bcond = ui.CreatePropertyCondition(UIA_AutomationIdPropertyId, &VARIANT::from(BSTR::from("probe-status")))?;
        let btn = win.FindFirst(TreeScope_Descendants, &bcond)?;
        for n in 1..=2 {
            let inv: IUIAutomationInvokePattern = btn.GetCurrentPatternAs(UIA_InvokePatternId)?;
            let t = Instant::now();
            inv.Invoke()?;
            let before = EVENTS.load(Ordering::SeqCst);
            while EVENTS.load(Ordering::SeqCst) == before && t.elapsed() < Duration::from_secs(3) {
                std::thread::sleep(Duration::from_millis(20));
            }
            println!("click {n}: events so far {} after {} ms; status name now '{}'", EVENTS.load(Ordering::SeqCst), t.elapsed().as_millis(), bs(&status.CurrentName()?));
        }
        ui.RemoveAllEventHandlers()?;
    }
    println!("total LiveRegionChanged events: {}", EVENTS.load(Ordering::SeqCst));
    Ok(())
}