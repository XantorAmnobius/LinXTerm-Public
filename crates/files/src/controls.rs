//! The controls of the windows on the remote desktop, as Windows' UI Automation describes them:
//! what an agent needs to find a button by its name instead of by its pixels, and to press it.
//!
//! The helper reads a bounded tree of the window in front (or of every window), keeps it as one
//! observation, and acts on a control of that observation only: once the tree is read again, or
//! the control has gone, an action aimed at the earlier one is refused.
//!
//! What crosses the channel is JSON, in a string: a request, and a tree or a refusal in answer.
use serde_json::{json, Value};

/// Controls in one observation, at most; deeper or later ones are left out, and the tree says so.
pub const MOST_CONTROLS: usize = 400;
/// The deepest a control may be under its window.
pub const MOST_DEPTH: usize = 14;
/// Characters of a name or a value kept.
pub const MOST_TEXT: usize = 200;
/// Characters set as a control's value at once.
pub const MOST_VALUE: usize = 4096;

/// What may be done to a control, by name.
pub const ACTIONS: &[&str] = &[
    "invoke",
    "set_value",
    "toggle",
    "select",
    "expand",
    "collapse",
    "focus",
    "scroll_into_view",
];

/// A request for the controls: of the window in front, or of every window of the desktop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Scope {
    pub whole_desktop: bool,
    pub depth: usize,
}

pub fn scope(request: &Value) -> Result<Scope, String> {
    let whole_desktop = match request["scope"].as_str().unwrap_or("window") {
        "window" => false,
        "desktop" => true,
        _ => return Err("Choose the scope window or desktop.".into()),
    };
    let depth = match &request["depth"] {
        Value::Null => MOST_DEPTH,
        depth => depth
            .as_u64()
            .filter(|d| (1..=MOST_DEPTH as u64).contains(d))
            .ok_or_else(|| format!("Choose a depth of 1 to {MOST_DEPTH}."))?
            as usize,
    };
    Ok(Scope {
        whole_desktop,
        depth,
    })
}

/// An action on one control of an observation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Action {
    pub observation: String,
    pub control: usize,
    pub action: String,
    pub value: String,
}

pub fn action(request: &Value) -> Result<Action, String> {
    let observation = request["observation"]
        .as_str()
        .filter(|o| !o.is_empty() && o.len() <= 64)
        .ok_or("Name the observation the control was read in.")?
        .to_string();
    let control = request["control"]
        .as_u64()
        .filter(|c| *c < MOST_CONTROLS as u64)
        .ok_or("Name the control by its number in the observation.")? as usize;
    let action = request["action"].as_str().unwrap_or("").to_string();
    if !ACTIONS.contains(&action.as_str()) {
        return Err(format!("Choose an action: {}.", ACTIONS.join(", ")));
    }
    let value = request["value"].as_str().unwrap_or("").to_string();
    if action == "set_value" {
        if request["value"].as_str().is_none() {
            return Err("Setting a value needs the value.".into());
        }
        if value.chars().count() > MOST_VALUE {
            return Err(format!("Set at most {MOST_VALUE} characters at once."));
        }
    } else if !value.is_empty() {
        return Err("Only set_value takes a value.".into());
    }
    Ok(Action {
        observation,
        control,
        action,
        value,
    })
}

/// Text as it is kept: without control characters, and no longer than [`MOST_TEXT`].
pub fn kept(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .take(MOST_TEXT)
        .collect()
}

/// One control, as it is told.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Control {
    pub parent: Option<usize>,
    pub kind: String,
    pub name: String,
    pub automation_id: String,
    pub class: String,
    pub rect: [i32; 4],
    pub enabled: bool,
    pub focused: bool,
    pub offscreen: bool,
    /// A value, when the control has one that is not a password.
    pub value: Option<String>,
    pub toggled: Option<&'static str>,
    pub selected: Option<bool>,
    pub expanded: Option<&'static str>,
    pub actions: Vec<&'static str>,
}

/// The observation as JSON: its id, its controls in the order read (a parent before its children),
/// and whether the limits left some out.
pub fn tree(observation: &str, controls: &[Control], clipped: bool) -> Value {
    let list: Vec<Value> = controls
        .iter()
        .enumerate()
        .map(|(number, c)| {
            let mut entry = json!({"control":number,"type":c.kind,"name":c.name,
                "rect":{"x":c.rect[0],"y":c.rect[1],"width":c.rect[2],"height":c.rect[3]},
                "enabled":c.enabled,"actions":c.actions});
            if let Some(parent) = c.parent {
                entry["parent"] = json!(parent);
            }
            if !c.automation_id.is_empty() {
                entry["id"] = json!(c.automation_id);
            }
            if !c.class.is_empty() {
                entry["class"] = json!(c.class);
            }
            if c.focused {
                entry["focused"] = json!(true);
            }
            if c.offscreen {
                entry["offscreen"] = json!(true);
            }
            if let Some(value) = &c.value {
                entry["value"] = json!(value);
            }
            if let Some(toggled) = c.toggled {
                entry["toggled"] = json!(toggled);
            }
            if let Some(selected) = c.selected {
                entry["selected"] = json!(selected);
            }
            if let Some(expanded) = c.expanded {
                entry["expanded"] = json!(expanded);
            }
            entry
        })
        .collect();
    json!({"observation":observation,"controls":list,"clipped":clipped})
}

/// UI Automation's name for a control type, without its prefix: Button, Edit, MenuItem and so on.
pub fn kind_name(id: i32) -> &'static str {
    match id {
        50000 => "Button",
        50001 => "Calendar",
        50002 => "CheckBox",
        50003 => "ComboBox",
        50004 => "Edit",
        50005 => "Hyperlink",
        50006 => "Image",
        50007 => "ListItem",
        50008 => "List",
        50009 => "Menu",
        50010 => "MenuBar",
        50011 => "MenuItem",
        50012 => "ProgressBar",
        50013 => "RadioButton",
        50014 => "ScrollBar",
        50015 => "Slider",
        50016 => "Spinner",
        50017 => "StatusBar",
        50018 => "Tab",
        50019 => "TabItem",
        50020 => "Text",
        50021 => "ToolBar",
        50022 => "ToolTip",
        50023 => "Tree",
        50024 => "TreeItem",
        50025 => "Custom",
        50026 => "Group",
        50027 => "Thumb",
        50028 => "DataGrid",
        50029 => "DataItem",
        50030 => "Document",
        50031 => "SplitButton",
        50032 => "Window",
        50033 => "Pane",
        50034 => "Header",
        50035 => "HeaderItem",
        50036 => "Table",
        50037 => "TitleBar",
        50038 => "Separator",
        50039 => "SemanticZoom",
        50040 => "AppBar",
        _ => "Control",
    }
}

#[cfg(windows)]
pub use automation::Automation;

/// Reads and acts through UI Automation. Everything runs on one thread of its own, which is the
/// only one that touches COM.
#[cfg(windows)]
mod automation {
    use super::{Action, Control, Scope, MOST_CONTROLS};
    use std::sync::mpsc;
    use windows::core::{Interface, BSTR};
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
    };
    use windows::Win32::UI::Accessibility::{
        CUIAutomation, ExpandCollapseState_Collapsed, ExpandCollapseState_Expanded,
        ExpandCollapseState_LeafNode, IUIAutomation, IUIAutomation2, IUIAutomationCacheRequest,
        IUIAutomationCondition, IUIAutomationElement, IUIAutomationExpandCollapsePattern,
        IUIAutomationInvokePattern, IUIAutomationScrollItemPattern,
        IUIAutomationSelectionItemPattern, IUIAutomationTogglePattern, IUIAutomationValuePattern,
        ToggleState_Off, ToggleState_On, TreeScope_Children, UIA_AutomationIdPropertyId,
        UIA_BoundingRectanglePropertyId, UIA_ClassNamePropertyId, UIA_ControlTypePropertyId,
        UIA_ExpandCollapsePatternId, UIA_HasKeyboardFocusPropertyId, UIA_InvokePatternId,
        UIA_IsEnabledPropertyId, UIA_IsOffscreenPropertyId, UIA_IsPasswordPropertyId,
        UIA_NamePropertyId, UIA_ScrollItemPatternId, UIA_SelectionItemPatternId,
        UIA_TogglePatternId, UIA_ValuePatternId,
    };
    use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

    enum Ask {
        Read(Scope, mpsc::Sender<Result<serde_json::Value, String>>),
        Act(Action, mpsc::Sender<Result<(), String>>),
    }

    /// The door to the thread that reads and acts.
    pub struct Automation {
        asks: mpsc::Sender<Ask>,
    }

    impl Automation {
        pub fn start() -> Automation {
            let (asks, asked) = mpsc::channel::<Ask>();
            std::thread::spawn(move || {
                let mut worker = Worker::new();
                for ask in asked {
                    match ask {
                        Ask::Read(scope, answer) => {
                            let _ = answer.send(worker.read(scope));
                        }
                        Ask::Act(action, answer) => {
                            let _ = answer.send(worker.act(&action));
                        }
                    }
                }
            });
            Automation { asks }
        }
        pub fn read(&self, scope: Scope) -> Result<serde_json::Value, String> {
            let (answer, answered) = mpsc::channel();
            self.asks
                .send(Ask::Read(scope, answer))
                .map_err(|_| "The controls cannot be read any more.".to_string())?;
            answered
                .recv_timeout(std::time::Duration::from_secs(20))
                .map_err(|_| "Reading the controls took too long.".to_string())?
        }
        pub fn act(&self, action: Action) -> Result<(), String> {
            let (answer, answered) = mpsc::channel();
            self.asks
                .send(Ask::Act(action, answer))
                .map_err(|_| "The controls cannot be used any more.".to_string())?;
            answered
                .recv_timeout(std::time::Duration::from_secs(20))
                .map_err(|_| "The control did not answer in time.".to_string())?
        }
    }

    struct Worker {
        automation: Option<IUIAutomation>,
        observation: String,
        seen: Vec<IUIAutomationElement>,
        count: u64,
    }

    fn text(value: windows::core::Result<BSTR>) -> String {
        value
            .map(|b| super::kept(&b.display().to_string()))
            .unwrap_or_default()
    }

    impl Worker {
        fn new() -> Worker {
            // SAFETY: this thread is the worker's own and uses COM only through this object.
            let automation = unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
                    .ok()
            };
            Worker {
                automation,
                observation: String::new(),
                seen: Vec::new(),
                count: 0,
            }
        }

        fn cache(automation: &IUIAutomation) -> windows::core::Result<IUIAutomationCacheRequest> {
            // SAFETY: plain COM calls on an object this thread owns.
            unsafe {
                let cache = automation.CreateCacheRequest()?;
                for property in [
                    UIA_NamePropertyId,
                    UIA_ControlTypePropertyId,
                    UIA_BoundingRectanglePropertyId,
                    UIA_IsEnabledPropertyId,
                    UIA_IsOffscreenPropertyId,
                    UIA_HasKeyboardFocusPropertyId,
                    UIA_AutomationIdPropertyId,
                    UIA_ClassNamePropertyId,
                    UIA_IsPasswordPropertyId,
                ] {
                    cache.AddProperty(property)?;
                }
                for pattern in [
                    UIA_InvokePatternId,
                    UIA_ValuePatternId,
                    UIA_TogglePatternId,
                    UIA_SelectionItemPatternId,
                    UIA_ExpandCollapsePatternId,
                    UIA_ScrollItemPatternId,
                ] {
                    cache.AddPattern(pattern)?;
                }
                Ok(cache)
            }
        }

        fn describe(element: &IUIAutomationElement, parent: Option<usize>) -> Control {
            // SAFETY: reads of what the cache request fetched with the element.
            unsafe {
                let rect: RECT = element.CachedBoundingRectangle().unwrap_or_default();
                let password = element
                    .CachedIsPassword()
                    .map(|b| b.as_bool())
                    .unwrap_or(true);
                let mut control = Control {
                    parent,
                    kind: super::kind_name(element.CachedControlType().map(|t| t.0).unwrap_or(0))
                        .to_string(),
                    name: text(element.CachedName()),
                    automation_id: text(element.CachedAutomationId()),
                    class: text(element.CachedClassName()),
                    rect: [
                        rect.left,
                        rect.top,
                        rect.right - rect.left,
                        rect.bottom - rect.top,
                    ],
                    enabled: element
                        .CachedIsEnabled()
                        .map(|b| b.as_bool())
                        .unwrap_or(false),
                    focused: element
                        .CachedHasKeyboardFocus()
                        .map(|b| b.as_bool())
                        .unwrap_or(false),
                    offscreen: element
                        .CachedIsOffscreen()
                        .map(|b| b.as_bool())
                        .unwrap_or(false),
                    ..Control::default()
                };
                control.actions.push("focus");
                if element
                    .GetCachedPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
                    .is_ok()
                {
                    control.actions.push("invoke");
                }
                if let Ok(value) =
                    element.GetCachedPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
                {
                    // A password is never read; whether it can be set is still told.
                    if !password {
                        control.value = Some(text(value.CurrentValue()));
                    }
                    if !value
                        .CurrentIsReadOnly()
                        .map(|b| b.as_bool())
                        .unwrap_or(true)
                    {
                        control.actions.push("set_value");
                    }
                }
                if let Ok(toggle) =
                    element.GetCachedPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId)
                {
                    control.toggled = Some(match toggle.CurrentToggleState() {
                        Ok(state) if state == ToggleState_On => "on",
                        Ok(state) if state == ToggleState_Off => "off",
                        _ => "mixed",
                    });
                    control.actions.push("toggle");
                }
                if let Ok(item) = element.GetCachedPatternAs::<IUIAutomationSelectionItemPattern>(
                    UIA_SelectionItemPatternId,
                ) {
                    control.selected = Some(
                        item.CurrentIsSelected()
                            .map(|b| b.as_bool())
                            .unwrap_or(false),
                    );
                    control.actions.push("select");
                }
                if let Ok(expand) = element
                    .GetCachedPatternAs::<IUIAutomationExpandCollapsePattern>(
                        UIA_ExpandCollapsePatternId,
                    )
                {
                    let state = expand.CurrentExpandCollapseState().ok();
                    if state != Some(ExpandCollapseState_LeafNode) {
                        control.expanded = Some(match state {
                            Some(s) if s == ExpandCollapseState_Expanded => "expanded",
                            Some(s) if s == ExpandCollapseState_Collapsed => "collapsed",
                            _ => "partly",
                        });
                        control.actions.push("expand");
                        control.actions.push("collapse");
                    }
                }
                if element
                    .GetCachedPatternAs::<IUIAutomationScrollItemPattern>(UIA_ScrollItemPatternId)
                    .is_ok()
                {
                    control.actions.push("scroll_into_view");
                }
                control
            }
        }

        fn read(&mut self, scope: Scope) -> Result<serde_json::Value, String> {
            let automation = self
                .automation
                .clone()
                .ok_or("Windows' UI Automation is not available in this session.")?;
            let failed = |e: windows::core::Error| format!("The controls could not be read: {e}");
            // SAFETY: plain COM calls on objects this thread owns.
            let (root, shown, cache): (
                IUIAutomationElement,
                IUIAutomationCondition,
                IUIAutomationCacheRequest,
            ) = unsafe {
                // A window that does not answer is given up on, not waited for.
                if let Ok(newer) = automation.cast::<IUIAutomation2>() {
                    let _ = newer.SetConnectionTimeout(1500);
                    let _ = newer.SetTransactionTimeout(3000);
                }
                let cache = Self::cache(&automation).map_err(failed)?;
                let root = if scope.whole_desktop {
                    automation
                        .GetRootElementBuildCache(&cache)
                        .map_err(failed)?
                } else {
                    let window: HWND = GetForegroundWindow();
                    if window.is_invalid() {
                        return Err("No window is in front on the remote desktop.".into());
                    }
                    automation
                        .ElementFromHandleBuildCache(window, &cache)
                        .map_err(failed)?
                };
                (
                    root,
                    automation.ControlViewCondition().map_err(failed)?,
                    cache,
                )
            };
            let began = std::time::Instant::now();
            let mut controls: Vec<Control> = Vec::new();
            let mut seen: Vec<IUIAutomationElement> = Vec::new();
            let mut clipped = false;
            // Breadth first, so that what the limits leave out is the deepest and the last. The
            // children of a control are fetched together, with what is told of each, in one call.
            let mut queue: std::collections::VecDeque<(
                IUIAutomationElement,
                Option<usize>,
                usize,
            )> = std::collections::VecDeque::new();
            queue.push_back((root, None, 0));
            while let Some((element, parent, depth)) = queue.pop_front() {
                if controls.len() >= MOST_CONTROLS || began.elapsed().as_secs() >= 12 {
                    clipped = true;
                    break;
                }
                let number = controls.len();
                controls.push(Self::describe(&element, parent));
                if depth >= scope.depth {
                    // SAFETY: as above.
                    clipped |= unsafe { element.FindFirst(TreeScope_Children, &shown).is_ok() };
                    seen.push(element);
                    continue;
                }
                // SAFETY: as above.
                unsafe {
                    if let Ok(children) =
                        element.FindAllBuildCache(TreeScope_Children, &shown, &cache)
                    {
                        for index in 0..children.Length().unwrap_or(0) {
                            if let Ok(child) = children.GetElement(index) {
                                queue.push_back((child, Some(number), depth + 1));
                            }
                        }
                    }
                }
                seen.push(element);
            }
            self.count += 1;
            self.observation = format!(
                "o{}-{:x}",
                self.count,
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_nanos() as u64)
                    .unwrap_or(0)
            );
            self.seen = seen;
            Ok(super::tree(&self.observation, &controls, clipped))
        }

        fn act(&mut self, action: &Action) -> Result<(), String> {
            if action.observation != self.observation || self.observation.is_empty() {
                return Err("That observation is not the latest: read the controls again.".into());
            }
            let element = self
                .seen
                .get(action.control)
                .ok_or("That observation has no such control.")?;
            let gone = |e: windows::core::Error| {
                format!("The control could not do that; it may have gone or changed: {e}")
            };
            let lacking = |_| "That control does not do this: see its actions.".to_string();
            // SAFETY: plain COM calls on an element this thread read.
            unsafe {
                match action.action.as_str() {
                    "focus" => element.SetFocus().map_err(gone),
                    "invoke" => element
                        .GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
                        .map_err(lacking)?
                        .Invoke()
                        .map_err(gone),
                    "set_value" => {
                        let pattern = element
                            .GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
                            .map_err(lacking)?;
                        if pattern
                            .CurrentIsReadOnly()
                            .map(|b| b.as_bool())
                            .unwrap_or(true)
                        {
                            return Err("That control's value cannot be changed.".into());
                        }
                        pattern
                            .SetValue(&BSTR::from(action.value.as_str()))
                            .map_err(gone)
                    }
                    "toggle" => element
                        .GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId)
                        .map_err(lacking)?
                        .Toggle()
                        .map_err(gone),
                    "select" => element
                        .GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(
                            UIA_SelectionItemPatternId,
                        )
                        .map_err(lacking)?
                        .Select()
                        .map_err(gone),
                    "expand" | "collapse" => {
                        let pattern = element
                            .GetCurrentPatternAs::<IUIAutomationExpandCollapsePattern>(
                                UIA_ExpandCollapsePatternId,
                            )
                            .map_err(lacking)?;
                        if action.action == "expand" {
                            pattern.Expand().map_err(gone)
                        } else {
                            pattern.Collapse().map_err(gone)
                        }
                    }
                    "scroll_into_view" => element
                        .GetCurrentPatternAs::<IUIAutomationScrollItemPattern>(
                            UIA_ScrollItemPatternId,
                        )
                        .map_err(lacking)?
                        .ScrollIntoView()
                        .map_err(gone),
                    _ => Err("Unknown action.".into()),
                }
            }
        }
    }
}
