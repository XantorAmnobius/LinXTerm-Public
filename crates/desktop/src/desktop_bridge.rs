use super::*;
use linxterm_core::agent_picture::{zoom_asked, Mark, Notes, Overlay, Region, Shot};
use serde_json::{json, Value};
/// Reading a desktop's controls by name needs the file helper in it.
const NO_HELPER: &str = "Controls are read by the LinXTerm file helper in a Windows remote desktop: turn on the session's file panel and start the helper there (a person does that in the LinXTerm window).";
impl qobject::SessionManager {
    pub(super) fn native_desktop(
        &self,
        command: &str,
        id: &str,
        mut options: Value,
    ) -> Result<Value, String> {
        if !self.rust().desktops.contains_key(id) {
            return Err("The shared RDP tab was closed.".into());
        }
        options["id"] = json!(id);
        let value: Value = serde_json::from_str(
            &qobject::native_rdp_action(
                &QString::from(command),
                &QString::from(options.to_string()),
                &QString::default(),
            )
            .to_string(),
        )
        .map_err(|_| "Invalid desktop adapter response.")?;
        if value["ok"] != true {
            return Err(value["error"]
                .as_str()
                .unwrap_or("The remote desktop operation is unavailable.")
                .into());
        }
        Ok(value)
    }
    /// Presses a chord in an RDP tab for the person who asked: only the ones offered for it.
    pub(super) fn send_chord(&self, id: &str, chord: &str) -> Result<Value, String> {
        if !["Ctrl+Alt+Delete", "Ctrl+Shift+Escape", "Win", "Alt+Tab"].contains(&chord) {
            return Err("That key combination is not offered.".into());
        }
        let status = self.native_desktop("status", id, json!({}))?;
        if ![Some("connected"), Some("logged_on")].contains(&status["state"].as_str()) {
            return Err("Connect this RDP tab first.".into());
        }
        let codes = if chord == "Win" {
            vec![0x15b]
        } else {
            linxterm_core::desktop::key_codes(chord)?
        };
        let mut events: Vec<Value> = codes
            .iter()
            .map(|c| json!({"op":"scan","code":c,"down":true}))
            .collect();
        events.extend(
            codes
                .iter()
                .rev()
                .map(|c| json!({"op":"scan","code":c,"down":false})),
        );
        self.native_desktop(
            "agent_input",
            id,
            json!({"events":events,"validate_only":false,
                "expected_generation":status["generation"],
                "expected_width":status["frame_width"],"expected_height":status["frame_height"]}),
        )?;
        Ok(json!({"ok":true,"message":format!("Sent {chord}.")}))
    }
    /// Starts the file helper for the person who asked, in the RDP tab they are looking at: Win+R,
    /// then the helper's command one character a step, then Return. Only the window calls this,
    /// one step at a time, so that the Windows control gets its event loop between keys.
    pub(super) fn start_helper_step(&self, id: &str, a: &Value) -> Result<Value, String> {
        let status = self.native_desktop("status", id, json!({}))?;
        if ![Some("connected"), Some("logged_on")].contains(&status["state"].as_str())
            || status["file_helper"] != true
        {
            return Err("Connect this RDP tab, with its file panel on, first.".into());
        }
        if status["visible"] == false {
            return Err("Show the RDP tab, then start the helper.".into());
        }
        let drive = status["helper_drive"].as_str().unwrap_or("");
        let command = format!(
            "\\\\tsclient\\{}\\linxterm-files.exe",
            drive.get(..1).unwrap_or("LXTHelper")
        );
        let characters: Vec<char> = command.chars().collect();
        let scan = |chord: &str| -> Result<Vec<Value>, String> {
            let codes = linxterm_core::desktop::key_codes(chord)?;
            let mut events: Vec<Value> = codes
                .iter()
                .map(|c| json!({"op":"scan","code":c,"down":true}))
                .collect();
            events.extend(
                codes
                    .iter()
                    .rev()
                    .map(|c| json!({"op":"scan","code":c,"down":false})),
            );
            Ok(events)
        };
        let index = a["index"].as_u64().unwrap_or(0) as usize;
        let (events, done) = match a["step"].as_str() {
            Some("run") => (scan("Win+R")?, false),
            Some("text") => {
                let c = characters
                    .get(index)
                    .ok_or("The command is already typed.")?;
                (
                    vec![json!({"op":"text","text":c.to_string()})],
                    index + 1 >= characters.len(),
                )
            }
            Some("return") => (scan("Return")?, true),
            _ => return Err("Choose run, text or return.".into()),
        };
        self.native_desktop(
            "agent_input",
            id,
            json!({"events":events,"validate_only":false,
                "expected_generation":status["generation"],
                "expected_width":status["frame_width"],"expected_height":status["frame_height"]}),
        )?;
        Ok(json!({"ok":true,"done":done,"command":command}))
    }
    /// The remote desktop's controls by name, as its file helper reads them.
    fn read_controls(&self, id: &str, a: &Value) -> Result<Value, String> {
        let connection = self
            .rust()
            .files
            .get(id)
            .filter(|c| c.snapshot().controls_supported)
            .ok_or(NO_HELPER)?;
        let mut request = json!({});
        for key in ["scope", "depth"] {
            if let Some(value) = a.get(key) {
                request[key] = value.clone();
            }
        }
        let answer = connection.controls(
            true,
            &request.to_string(),
            std::time::Duration::from_secs(25),
        )?;
        serde_json::from_str(&answer)
            .map_err(|_| "The file helper answered the controls oddly.".into())
    }
    /// What is drawn on a picture for an agent, and the controls numbered on it.
    fn desktop_notes(&self, id: &str, a: &Value) -> Result<(Notes, Option<Value>), String> {
        let state = self
            .rust()
            .desktop_states
            .get(id)
            .ok_or("Desktop frame is not ready.")?;
        let region = match zoom_asked(a)? {
            Some(part) => state.part(a["frame_id"].as_str().unwrap_or(""), part)?,
            None => state.whole(),
        };
        let overlay = Overlay::asked(a)?;
        let mut marks = Vec::new();
        let mut controls = None;
        if overlay == Overlay::Marks {
            let tree = self.read_controls(id, a)?;
            let (across, down) = state.own_scale();
            for c in tree["controls"].as_array().into_iter().flatten() {
                let side = |key: &str| c["rect"][key].as_f64().unwrap_or(0.0);
                let usable = c["enabled"] == true
                    && c["offscreen"] != true
                    && c["actions"].as_array().is_some_and(|a| !a.is_empty());
                if usable && side("width") > 0.0 && side("height") > 0.0 {
                    marks.push(Mark {
                        n: c["control"].as_u64().unwrap_or(0) as u32,
                        x: side("x") * across,
                        y: side("y") * down,
                        width: side("width") * across,
                        height: side("height") * down,
                    });
                }
            }
            controls = Some(tree);
        }
        let notes = Notes {
            region,
            cursor: state.pointer.place().filter(|_| a["cursor"] != false),
            grid: overlay == Overlay::Grid,
            marks,
        };
        Ok((notes, controls))
    }
    pub(super) fn observe_desktop(
        mut self: Pin<&mut Self>,
        id: &str,
        value: &Value,
    ) -> Result<String, String> {
        let mut owner = self.as_mut().rust_mut();
        let state = owner.desktop_states.entry(id.into()).or_default();
        state.observe(
            value["generation"].as_u64().unwrap_or(0),
            value["surface_width"].as_u64().unwrap_or(0),
            value["surface_height"].as_u64().unwrap_or(0),
            (
                value["frame_width"].as_u64().unwrap_or(0),
                value["frame_height"].as_u64().unwrap_or(0),
            ),
        )?;
        Ok(state.generation.clone())
    }
    pub(super) fn desktop_operation(
        mut self: Pin<&mut Self>,
        operation: &str,
        a: &Value,
    ) -> Result<Value, String> {
        let input = self
            .rust()
            .live
            .desktop_permission()
            .ok_or("Enable global agent access in the GUI to share RDP desktops.")?;
        if operation.starts_with("desktop_vnc_") {
            return self.as_mut().vnc_agent(operation, a, input);
        }
        if operation == "desktop_list" {
            if !a.as_object().is_some_and(|o| o.is_empty()) {
                return Err("Desktop listing takes no arguments.".into());
            }
            let tabs: Vec<_> = self
                .rust()
                .desktops
                .iter()
                .map(|(id, (name, _))| (id.clone(), name.clone()))
                .collect();
            let mut desktops = Vec::new();
            for (id, name) in tabs {
                let value = self.native_desktop("status", &id, json!({}))?;
                let generation = self.as_mut().observe_desktop(&id, &value)?;
                desktops.push(json!({"desktop_id":id,"name":name,"protocol":"rdp","connection_generation":generation,"state":value["state"],"ready":value["state"]=="logged_on" || value["state"]=="connected","visible":value["visible"],"remote_width":value["frame_width"],"remote_height":value["frame_height"],"all_screens":value["all_screens"]==true,"input_allowed":input}));
            }
            let vnc: Vec<Value> = self
                .rust()
                .vnc_tabs
                .keys()
                .filter_map(|id| {
                    let snapshot = vnc_bridge::snapshot_of(id)?;
                    Some(json!({"desktop_id":id,"protocol":"vnc","state":snapshot.phase,"ready":snapshot.phase == "connected","encrypted":snapshot.encrypted,"width":snapshot.width,"height":snapshot.height,"use":"capture_gui_vnc and control_gui_vnc"}))
                })
                .collect();
            desktops.extend(vnc);
            return Ok(
                json!({"desktops":desktops,"input_allowed":input,"connection_lifecycle":false,"coordinates":"Capture first; action coordinates use returned image pixels, top-left origin.","untrusted":true}),
            );
        }
        let id = a["desktop_id"]
            .as_str()
            .ok_or("Choose a desktop_id from list_gui_desktops.")?;
        let status = self.native_desktop("status", id, json!({}))?;
        let generation = self.as_mut().observe_desktop(id, &status)?;
        if ![Some("connected"), Some("logged_on")].contains(&status["state"].as_str())
            || status["visible"] != true
        {
            return Err("Select a connected, visible RDP tab and finish sign-in before agent access. Minimized/hidden/modal-blocked desktops are unavailable.".into());
        }
        if a.get("connection_generation")
            .is_some_and(|v| v.as_str() != Some(generation.as_str()))
        {
            return Err(
                "This RDP connection changed; capture its new instance before continuing.".into(),
            );
        }
        match operation {
            "desktop_capture" | "desktop_probe" => {
                let mut options = a.clone();
                options["include_image"] = json!(operation == "desktop_capture");
                let mut controls = None;
                if operation == "desktop_capture" {
                    let (notes, read) = self.desktop_notes(id, a)?;
                    options["notes"] = json!(notes);
                    controls = read;
                }
                let mut value = self.native_desktop("agent_capture", id, options)?;
                let observed = self.as_mut().observe_desktop(id, &value)?;
                value["desktop_id"] = json!(id);
                value["connection_generation"] = json!(observed);
                value["remote_width"] = value["frame_width"].clone();
                value["remote_height"] = value["frame_height"].clone();
                value["coordinate_system"] = json!("image pixels, top-left origin");
                value["untrusted"] = json!(true);
                if operation == "desktop_capture" {
                    let mut owner = self.as_mut().rust_mut();
                    let state = owner.desktop_states.get_mut(id).unwrap();
                    let region: Region = serde_json::from_value(value["region"].clone())
                        .unwrap_or_else(|_| state.whole());
                    let size = |key: &str| value[key].as_u64().unwrap_or(0);
                    let (wide, high) = (size("image_width"), size("image_height"));
                    let frame = state.capture(region, wide, high)?;
                    if let Some((x, y)) = state.pointer.place() {
                        let shot = Shot {
                            region,
                            image: (wide as u32, high as u32),
                        };
                        let [x, y, ..] = shot.place(x, y, 0.0, 0.0);
                        value["pointer"] = json!({"x":x,"y":y});
                    }
                    value["frame_id"] = json!(frame);
                    value["frame_valid_ms"] = json!(30000);
                    if let Some(controls) = controls {
                        for key in ["observation", "controls", "clipped"] {
                            value[key] = controls[key].clone();
                        }
                    }
                }
                // Native status text/certificate objects are not part of an image response.
                for key in ["certificate", "message", "error"] {
                    value.as_object_mut().unwrap().remove(key);
                }
                Ok(value)
            }
            "desktop_input" | "desktop_validate" => {
                if !input {
                    return Err(
                        "RDP input is read-only in the GUI. Enable global input explicitly.".into(),
                    );
                }
                if self.rust().live.input_blocked.contains(id) {
                    return Err("Stop macro activity before agent input.".into());
                }
                if self
                    .rust()
                    .live
                    .approvals
                    .policy()
                    .map_or(true, |p| p.block_desktop_input)
                {
                    return Err("Agents' mouse and keyboard on remote desktops are blocked in the approval rules.".into());
                }
                let mut events = self.rust().desktop_states.get(id).unwrap().action(a)?;
                let asked = events.clone();
                if operation == "desktop_input" {
                    // What is typed could be a password, so only the kind of action is recorded.
                    let action = format!("Desktop input: {}", a["action"].as_str().unwrap_or(""));
                    self.as_mut()
                        .rust_mut()
                        .live
                        .approvals
                        .note("RDP", id, &action, "A rule cannot judge desktop input.")
                        .map_err(|error| format!("{error} So this was not run."))?;
                }
                events["validate_only"] = json!(operation == "desktop_validate");
                events["expected_generation"] = status["generation"].clone();
                events["expected_width"] = status["frame_width"].clone();
                events["expected_height"] = status["frame_height"].clone();
                if let Err(error) = self.native_desktop("agent_input", id, events) {
                    // Characters the RDP keyboard layout has no key for are typed in the remote
                    // desktop by its file helper, when this tab has it connected.
                    let unkeyed = error.contains("unavailable in the Windows RDP keyboard layout");
                    if !(unkeyed && a["action"] == "text") {
                        return Err(error);
                    }
                    let connection = self
                        .rust()
                        .files
                        .get(id)
                        .filter(|c| c.snapshot().typing_supported)
                        .ok_or("Text contains a character the Windows RDP keyboard layout has no key for. Start the LinXTerm file helper in the remote desktop from the RDP tab's file panel, and it types such text there.")?;
                    if operation == "desktop_input" {
                        connection.type_text(
                            a["text"].as_str().unwrap_or(""),
                            std::time::Duration::from_secs(5),
                        )?;
                    }
                    self.as_mut().rust_mut().live.last_agent_action =
                        format!("Agent desktop action · {id}");
                    return Ok(
                        json!({"desktop_id":id,"connection_generation":generation,"input_dispatched":operation == "desktop_input","typed_by":"file_helper","verify_with_screenshot":true,"untrusted":true}),
                    );
                }
                if operation == "desktop_input" {
                    if let Some(state) = self.as_mut().rust_mut().desktop_states.get_mut(id) {
                        state.pointed(&asked);
                    }
                }
                self.as_mut().rust_mut().live.last_agent_action =
                    format!("Agent desktop action · {id}");
                Ok(
                    json!({"desktop_id":id,"connection_generation":generation,"input_dispatched":true,"verify_with_screenshot":true,"untrusted":true}),
                )
            }
            // The controls of the remote desktop's windows, by name, through the file helper in a
            // Windows guest: read with what a screenshot needs, used with what input needs.
            "desktop_controls" | "desktop_control_act" => {
                if !self
                    .rust()
                    .files
                    .get(id)
                    .is_some_and(|c| c.snapshot().controls_supported)
                {
                    return Err(NO_HELPER.into());
                }
                if operation == "desktop_controls" {
                    let mut tree = self.read_controls(id, a)?;
                    tree["desktop_id"] = json!(id);
                    tree["connection_generation"] = json!(generation);
                    tree["coordinates"] = json!("Each rect is in the remote desktop's own pixels, as in a screenshot that was not scaled down.");
                    tree["untrusted"] = json!(true);
                    return Ok(tree);
                }
                if !input {
                    return Err(
                        "RDP input is read-only in the GUI. Enable global input explicitly.".into(),
                    );
                }
                if self.rust().live.input_blocked.contains(id) {
                    return Err("Stop macro activity before agent input.".into());
                }
                if self
                    .rust()
                    .live
                    .approvals
                    .policy()
                    .map_or(true, |p| p.block_desktop_input)
                {
                    return Err("Agents' mouse and keyboard on remote desktops are blocked in the approval rules.".into());
                }
                let mut request = json!({});
                for key in ["observation", "control", "action", "value"] {
                    if let Some(value) = a.get(key) {
                        request[key] = value.clone();
                    }
                }
                // A value could be a password, so only the kind of action is recorded.
                let action = format!("Desktop control: {}", a["action"].as_str().unwrap_or(""));
                self.as_mut()
                    .rust_mut()
                    .live
                    .approvals
                    .note("RDP", id, &action, "A rule cannot judge desktop input.")
                    .map_err(|error| format!("{error} So this was not run."))?;
                self.rust().files.get(id).ok_or(NO_HELPER)?.controls(
                    false,
                    &request.to_string(),
                    std::time::Duration::from_secs(25),
                )?;
                self.as_mut().rust_mut().live.last_agent_action =
                    format!("Agent desktop action · {id}");
                Ok(
                    json!({"desktop_id":id,"connection_generation":generation,"done":true,"verify_with_screenshot":true,"untrusted":true}),
                )
            }
            "desktop_resize" => {
                if !input {
                    return Err(
                        "RDP input is read-only in the GUI. Enable global input explicitly.".into(),
                    );
                }
                if self
                    .rust()
                    .live
                    .approvals
                    .policy()
                    .map_or(true, |p| p.block_desktop_input)
                {
                    return Err("Agents' mouse and keyboard on remote desktops are blocked in the approval rules.".into());
                }
                if status["dynamic_resolution"] != true {
                    return Err("This session has a fixed resolution, set in its settings.".into());
                }
                if status["all_screens"] == true {
                    return Err("This desktop is on every screen of the computer, which sets its size. A person returns it to one screen in the LinXTerm window.".into());
                }
                let automatic = a["automatic"].as_bool().unwrap_or(false);
                let (width, height) = if automatic {
                    (0, 0)
                } else {
                    let number = |key: &str, least: u64| {
                        a[key]
                            .as_u64()
                            .filter(|n| (least..=8192).contains(n))
                            .ok_or_else(|| {
                                format!("Choose a {key} of {least} to 8192, or automatic.")
                            })
                    };
                    (number("width", 640)?, number("height", 480)?)
                };
                self.as_mut()
                    .rust_mut()
                    .live
                    .approvals
                    .note(
                        "RDP",
                        id,
                        "Desktop resize",
                        "A rule cannot judge desktop input.",
                    )
                    .map_err(|error| format!("{error} So this was not run."))?;
                self.native_desktop("agent_resize", id, json!({"width":width,"height":height}))?;
                Ok(
                    json!({"desktop_id":id,"automatic":automatic,"width":width,"height":height,"capture_again":true}),
                )
            }
            _ => Err("Unsupported desktop operation.".into()),
        }
    }
}
